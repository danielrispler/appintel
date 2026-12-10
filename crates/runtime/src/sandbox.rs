use rustix::{
    fs::{Mode, OFlags, mkdirat, openat},
    process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid},
};
use std::{
    collections::BTreeSet,
    ffi::OsString,
    fs,
    io::{self, Read},
    net::TcpListener,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use crate::{DataFolder, Pin};

/// Wall-clock and output limits for one engine invocation.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub wall_clock: Duration,
    /// Cap on each of stdout and stderr, in bytes.
    pub output_bytes: usize,
}

/// One engine invocation: its arguments, the extra read-only paths it needs
/// (such as AppIntel's rules) and its limits. The analysed repository is
/// always readable and the scratch directory is the only writable place.
#[derive(Clone, Debug)]
pub struct Invocation {
    pub args: Vec<OsString>,
    pub reads: Vec<PathBuf>,
    pub limits: Limits,
}

/// What happened to one engine invocation. The engine adapter records every
/// variant other than `Exited` in coverage.
#[derive(Debug)]
pub enum EngineRun {
    /// Fail closed: the engine was not started, for this reason.
    NotStarted { reason: String },
    /// The engine exited within its limits.
    Exited {
        status: ExitStatus,
        stdout: Vec<u8>,
        stderr: Vec<u8>,
    },
    /// The wall-clock limit expired and the engine's process group was killed.
    TimedOut { stdout: Vec<u8>, stderr: Vec<u8> },
    /// Output passed the cap and the engine's process group was killed. The
    /// output kept is truncated to the cap.
    OutputCapped { stdout: Vec<u8>, stderr: Vec<u8> },
}

/// Always the system binary, never looked up on `PATH`.
const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

/// Deny-default Seatbelt profile. Every path comes in as a `-D` parameter, so
/// no path text is ever parsed as profile syntax. `system.sb` is Apple's base
/// for dyld and libSystem; the network rules it grants are denied again below.
/// Reads are an allowlist: the executable, the repository, the extra reads,
/// the scratch directory and system libraries. Forking is denied by default.
const PROFILE: &str = r#"(version 1)
(deny default)
(import "system.sb")
(deny network*)
(deny process-exec)
(deny file-write*)
(allow process-exec (literal (param "EXECUTABLE")))
(allow sysctl-read)
(allow file-read* (literal "/dev/null") (literal "/dev/random") (literal "/dev/urandom")
       (subpath "/usr/lib") (subpath "/System/Library")
       (subpath "/System/Volumes/Preboot/Cryptexes") (subpath "/System/Cryptexes"))
(allow file-write* (literal "/dev/null"))
(allow file-read* (literal (param "EXECUTABLE")) (subpath (param "REPOSITORY")))
(allow file-read* file-write* (subpath (param "SCRATCH")))
"#;

/// Excluded file classes stay unreadable even inside the repository
/// (threat model section 5): `.env*`, key and certificate files. The volume
/// may be case-insensitive, so each letter matches either case. The patterns
/// escape no letters.
const MASKED: [&str; 3] = [
    r"/\.env[^/]*$",
    r"\.(pem|key|p12|pfx|ppk|crt|cer|der|jks|keystore)$",
    r"/id_(rsa|dsa|ecdsa|ed25519)$",
];

/// Whether a repository-relative path is in a class `MASKED` keeps
/// unreadable. Same classes as the profile's patterns, ignoring ASCII case.
pub fn is_masked(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    name.starts_with(".env")
        || name.rsplit_once('.').is_some_and(|(_, extension)| {
            matches!(
                extension,
                "pem" | "key" | "p12" | "pfx" | "ppk" | "crt" | "cer" | "der" | "jks" | "keystore"
            )
        })
        || matches!(
            name.as_str(),
            "id_rsa" | "id_dsa" | "id_ecdsa" | "id_ed25519"
        )
}

fn case_insensitive(pattern: &str) -> String {
    pattern
        .chars()
        .map(|c| {
            if c.is_ascii_alphabetic() {
                format!("[{}{}]", c.to_ascii_lowercase(), c.to_ascii_uppercase())
            } else {
                c.to_string()
            }
        })
        .collect()
}

/// The profile and its `-D` parameters for one invocation. All paths must be
/// canonical. Their ancestors get metadata access only, which `realpath`
/// needs.
fn profile(
    executable: &Path,
    repository: &Path,
    reads: &[PathBuf],
    scratch: &Path,
) -> (String, Vec<(String, PathBuf)>) {
    let mut text = PROFILE.to_owned();
    let mut params = vec![
        ("EXECUTABLE".to_owned(), executable.to_owned()),
        ("REPOSITORY".to_owned(), repository.to_owned()),
        ("SCRATCH".to_owned(), scratch.to_owned()),
    ];
    for (index, read) in reads.iter().enumerate() {
        let name = format!("READ_{index}");
        text.push_str(&format!(
            "(allow file-read* (subpath (param \"{name}\")))\n"
        ));
        params.push((name, read.clone()));
    }
    let ancestors: BTreeSet<PathBuf> = params
        .iter()
        .flat_map(|(_, path)| path.ancestors().skip(1).map(Path::to_owned))
        .collect();
    for (index, ancestor) in ancestors.into_iter().enumerate() {
        let name = format!("ANCESTOR_{index}");
        text.push_str(&format!(
            "(allow file-read-metadata (literal (param \"{name}\")))\n"
        ));
        params.push((name, ancestor));
    }
    text.push_str("(deny file-read*");
    for pattern in MASKED {
        text.push_str(&format!(" (regex #\"{}\")", case_insensitive(pattern)));
    }
    text.push_str(")\n");
    (text, params)
}

/// The startup self-test probe, run by bash through the same profile
/// generator. It uses builtins only, since the profile denies forking:
/// `$1` is a file outside the allowlist, `$2` a path outside the scratch
/// directory and `$3` the port of a local listener.
const SELF_TEST: &str = r#"
: > "$PWD/started" || exit 10
if : < "$1"; then exit 11; fi
if : > "$2"; then exit 12; fi
if : 3<>"/dev/tcp/127.0.0.1/$3"; then exit 13; fi
echo confined
"#;

/// The macOS `sandbox-exec` runner for external engines (threat model section 5).
pub struct Sandbox<'a> {
    folder: &'a DataFolder,
    launcher: PathBuf,
    unavailable: Option<String>,
}

impl<'a> Sandbox<'a> {
    /// Run the startup self-test (threat model section 5.1). If it fails, the
    /// sandbox counts as unavailable and no engine is ever started.
    pub fn new(folder: &'a DataFolder) -> Self {
        Self::with_launcher(folder, PathBuf::from(SANDBOX_EXEC))
    }

    fn with_launcher(folder: &'a DataFolder, launcher: PathBuf) -> Self {
        let mut sandbox = Self {
            folder,
            launcher,
            unavailable: None,
        };
        sandbox.unavailable = sandbox.self_test().err();
        sandbox
    }

    /// Why the sandbox is unavailable, if it is.
    pub fn unavailable(&self) -> Option<&str> {
        self.unavailable.as_deref()
    }

    /// Run the installed pinned tool under the sandbox. Fails closed: with the
    /// sandbox unavailable or the tool unverified, nothing is started and the
    /// result carries the reason. The tool's SHA-256 is checked again right
    /// before it is launched.
    pub fn run(&self, pin: &Pin, invocation: &Invocation) -> EngineRun {
        if let Some(reason) = &self.unavailable {
            return EngineRun::NotStarted {
                reason: format!("sandbox unavailable: {reason}"),
            };
        }
        match self.folder.verified_tool(pin) {
            Ok(executable) => self.launch(&executable, invocation),
            Err(error) => EngineRun::NotStarted {
                reason: format!("{} {} not verified: {error}", pin.name, pin.version),
            },
        }
    }

    fn self_test(&self) -> Result<(), String> {
        let probe = "the sandbox self-test probe";
        let data = self.folder.path().map_err(|error| error.to_string())?;
        let outside_read = data.join(".appintel-data");
        let outside_write = data.join(".sandbox-self-test");
        let _ = fs::remove_file(&outside_write);
        let listener = TcpListener::bind("127.0.0.1:0")
            .and_then(|listener| listener.set_nonblocking(true).map(|()| listener))
            .map_err(|error| format!("no local listener for the self-test: {error}"))?;
        let port = listener
            .local_addr()
            .map_err(|error| error.to_string())?
            .port();
        let invocation = Invocation {
            args: vec![
                "-c".into(),
                SELF_TEST.into(),
                "probe".into(),
                outside_read.into(),
                outside_write.clone().into(),
                port.to_string().into(),
            ],
            reads: Vec::new(),
            limits: Limits {
                wall_clock: Duration::from_secs(10),
                output_bytes: 64 * 1024,
            },
        };
        let run = self.launch(Path::new("/bin/bash"), &invocation);
        if listener.accept().is_ok() {
            return Err(format!("{probe} could open a network connection"));
        }
        if fs::symlink_metadata(&outside_write).is_ok() {
            let _ = fs::remove_file(&outside_write);
            return Err(format!("{probe} could write outside its scratch directory"));
        }
        match run {
            EngineRun::Exited { status, stdout, .. }
                if status.success() && stdout == b"confined\n" =>
            {
                Ok(())
            }
            EngineRun::Exited { status, stderr, .. } => Err(match status.code() {
                Some(10) => format!("{probe} could not write to its scratch directory"),
                Some(11) => format!("{probe} could read outside its allowlist"),
                Some(12) => format!("{probe} could write outside its scratch directory"),
                Some(13) => format!("{probe} could open a network connection"),
                _ => {
                    let stderr = String::from_utf8_lossy(&stderr[..stderr.len().min(300)])
                        .replace(|c: char| c.is_control(), " ");
                    format!("{probe} did not run ({status}): {}", stderr.trim())
                }
            }),
            EngineRun::NotStarted { reason } => Err(reason),
            EngineRun::TimedOut { .. } | EngineRun::OutputCapped { .. } => {
                Err(format!("{probe} did not finish"))
            }
        }
    }

    /// A fresh private scratch directory under `scratch/` in the data folder.
    fn scratch(&self) -> io::Result<PathBuf> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let data = self.folder.path()?.to_owned();
        match mkdirat(&self.folder.directory, "scratch", Mode::RWXU) {
            Ok(()) | Err(rustix::io::Errno::EXIST) => {}
            Err(error) => return Err(error.into()),
        }
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let parent = fs::File::from(openat(
            &self.folder.directory,
            "scratch",
            flags,
            Mode::empty(),
        )?);
        crate::data_folder::check_private_file(&parent, "scratch folder")?;
        loop {
            let name = format!(
                "run-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            match mkdirat(&parent, name.as_str(), Mode::RWXU) {
                Ok(()) => return Ok(data.join("scratch").join(name)),
                Err(rustix::io::Errno::EXIST) => continue,
                Err(error) => return Err(error.into()),
            }
        }
    }

    /// Run `executable` under the generated profile and the invocation's
    /// limits, in a fresh scratch directory that is removed afterwards.
    fn launch(&self, executable: &Path, invocation: &Invocation) -> EngineRun {
        let not_started = |reason: String| EngineRun::NotStarted { reason };
        let scratch = match self.scratch() {
            Ok(scratch) => scratch,
            Err(error) => return not_started(format!("no scratch directory: {error}")),
        };
        let run = (|| {
            let executable = executable.canonicalize()?;
            let reads = invocation
                .reads
                .iter()
                .map(|path| path.canonicalize())
                .collect::<io::Result<Vec<_>>>()?;
            let (text, params) = profile(&executable, &self.folder.repository, &reads, &scratch);
            let mut command = Command::new(&self.launcher);
            command.arg("-p").arg(text);
            for (name, value) in params {
                let mut define = OsString::from(format!("{name}="));
                define.push(value);
                command.arg("-D").arg(define);
            }
            command
                .arg("--")
                .arg(&executable)
                .args(&invocation.args)
                .env_clear()
                .current_dir(&scratch)
                .stdin(Stdio::null());
            Ok(command)
        })()
        .map_err(|error: io::Error| format!("engine not started: {error}"))
        .and_then(|command| {
            supervise(command, invocation.limits)
                .map_err(|error| format!("could not run {}: {error}", self.launcher.display()))
        });
        let _ = fs::remove_dir_all(&scratch);
        run.unwrap_or_else(not_started)
    }
}

/// Spawn `command` as the leader of a new process group and enforce `limits`.
/// When the leader exits, or a limit is hit, the whole group is killed before
/// the leader is reaped, so its group id cannot be reused in between and no
/// member of the group outlives the run.
fn supervise(mut command: Command, limits: Limits) -> io::Result<EngineRun> {
    let mut child = command
        .process_group(0)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let pid = Pid::from_raw(child.id() as i32).expect("a child has a positive pid");
    let capped = Arc::new(AtomicBool::new(false));
    let read = |stream: Option<Box<dyn Read + Send>>| {
        let capped = capped.clone();
        let cap = limits.output_bytes;
        let kept = Arc::new(Mutex::new(Vec::new()));
        let buffer = kept.clone();
        let reader = std::thread::spawn(move || {
            let Some(mut stream) = stream else { return };
            let mut chunk = [0; 8192];
            while let Ok(read @ 1..) = stream.read(&mut chunk) {
                let mut kept = buffer.lock().expect("output buffer poisoned");
                let room = cap - kept.len();
                kept.extend_from_slice(&chunk[..read.min(room)]);
                if read > room {
                    capped.store(true, Ordering::SeqCst);
                    return;
                }
            }
        });
        (reader, kept)
    };
    let stdout = read(child.stdout.take().map(|s| Box::new(s) as _));
    let stderr = read(child.stderr.take().map(|s| Box::new(s) as _));
    let deadline = Instant::now() + limits.wall_clock;
    let options = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    let timed_out = loop {
        match waitid(WaitId::Pid(pid), options) {
            Ok(None) | Err(rustix::io::Errno::INTR) => {}
            // Exited, or waiting failed: either way the group is killed below.
            Ok(Some(_)) | Err(_) => break false,
        }
        if capped.load(Ordering::SeqCst) {
            break false;
        }
        if Instant::now() >= deadline {
            break true;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    // The result is ignored: there is nothing more to do if it fails. On
    // macOS it is ESRCH or EPERM once only the exited, unreaped leader is left.
    let _ = kill_process_group(pid, Signal::KILL);
    let status = child.wait()?;
    // Readers end at end of file. A process that escaped the group could hold
    // a pipe open, so they get a short grace period and are then abandoned.
    let grace = Instant::now() + Duration::from_secs(1);
    while !(stdout.0.is_finished() && stderr.0.is_finished()) && Instant::now() < grace {
        std::thread::sleep(Duration::from_millis(10));
    }
    let take = |kept: Arc<Mutex<Vec<u8>>>| {
        std::mem::take(&mut *kept.lock().expect("output buffer poisoned"))
    };
    let (stdout, stderr) = (take(stdout.1), take(stderr.1));
    Ok(if timed_out {
        EngineRun::TimedOut { stdout, stderr }
    } else if capped.load(Ordering::SeqCst) {
        EngineRun::OutputCapped { stdout, stderr }
    } else {
        EngineRun::Exited {
            status,
            stdout,
            stderr,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io};
    use tempfile::tempdir;

    const BASH: &str = "/bin/bash";

    #[test]
    fn masked_classes_match_the_profile_patterns_ignoring_case() {
        for path in [
            ".env",
            "app/.env.local",
            "src/.ENV.ts",
            "certs/server.pem",
            "a/b.KEY",
            "store.p12",
            "id_rsa",
            "home/.ssh/ID_ED25519",
            "x/.pem",
        ] {
            assert!(is_masked(path), "{path}");
        }
        for path in [
            "env.ts",
            "src/my.env",
            "app/.envelope/x.ts",
            "key.ts",
            "pem/route.ts",
            "id_rsa.pub",
            "docs/id_rsa_guide.md",
        ] {
            assert!(!is_masked(path), "{path}");
        }
    }

    fn limits() -> Limits {
        Limits {
            wall_clock: Duration::from_secs(20),
            output_bytes: 1024 * 1024,
        }
    }

    /// Run a bash script as the probe engine, with `args` as `$1`, `$2`, ...
    fn probe(sandbox: &Sandbox, script: &str, args: &[&Path]) -> (String, String) {
        let mut all: Vec<OsString> = vec!["-c".into(), script.into(), "probe".into()];
        all.extend(args.iter().map(|path| path.as_os_str().to_owned()));
        let invocation = Invocation {
            args: all,
            reads: Vec::new(),
            limits: limits(),
        };
        match sandbox.launch(Path::new(BASH), &invocation) {
            EngineRun::Exited { stdout, stderr, .. } => (
                String::from_utf8(stdout).unwrap(),
                String::from_utf8(stderr).unwrap(),
            ),
            other => panic!("probe did not exit normally: {other:?}"),
        }
    }

    fn lines(stdout: &str) -> Vec<&str> {
        stdout.lines().collect()
    }

    #[test]
    fn security_test_1_path_containment_sandboxed_probe() {
        use std::os::unix::fs::symlink;
        let platform = tempdir().unwrap();
        let repository = tempdir().unwrap();
        let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
        let sandbox = Sandbox::new(&folder);
        let outside = tempdir().unwrap();
        let canary = outside.path().join("canary.txt");
        fs::write(&canary, "outside canary\n").unwrap();
        fs::write(repository.path().join("inside.txt"), "inside\n").unwrap();
        symlink(&canary, repository.path().join("escape.txt")).unwrap();
        symlink("inside.txt", repository.path().join("alias.txt")).unwrap();
        let script = r#"
            if read line < "$1/alias.txt"; then echo "alias=$line"; else echo alias=denied; fi
            if read line < "$1/escape.txt"; then echo "escape=$line"; else echo escape=denied; fi
        "#;
        let (stdout, stderr) = probe(&sandbox, script, &[repository.path()]);
        assert_eq!(
            lines(&stdout),
            ["alias=inside", "escape=denied"],
            "{stderr}"
        );
    }

    #[test]
    fn security_test_2_sandbox_properties() {
        let platform = tempdir().unwrap();
        let repository = tempdir().unwrap();
        let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
        let sandbox = Sandbox::new(&folder);
        let repository = repository.path().canonicalize().unwrap();
        fs::write(repository.join("app.ts"), "export {}\n").unwrap();
        fs::write(repository.join(".env"), "API_KEY=canary\n").unwrap();
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());
        let home_canary = tempfile::Builder::new()
            .prefix(".appintel-canary-")
            .tempfile_in(&home)
            .unwrap();
        let outside = tempdir().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = PathBuf::from(listener.local_addr().unwrap().port().to_string());

        let script = r#"
            if : < "$1/app.ts"; then echo repository=read; else echo repository=denied; fi
            if : < "$1/.env"; then echo env-canary=read; else echo env-canary=denied; fi
            if : < "$2"; then echo home-canary=read; else echo home-canary=denied; fi
            if : > "$PWD/scratch-file"; then echo scratch=written; else echo scratch=denied; fi
            if : > "$1/planted"; then echo repository-write=written; else echo repository-write=denied; fi
            if : > "$3/planted"; then echo outside-write=written; else echo outside-write=denied; fi
            if : 3<>"/dev/tcp/127.0.0.1/$4"; then echo tcp=connected; else echo tcp=denied; fi
            if : 3<>"/dev/udp/127.0.0.1/$4"; then echo udp=opened; else echo udp=denied; fi
            if : 3<>"/dev/tcp/example.com/80"; then echo dns=connected; else echo dns=failed; fi
            declare -x
        "#;
        let (stdout, stderr) = probe(
            &sandbox,
            script,
            &[&repository, home_canary.path(), outside.path(), &port],
        );
        let lines = lines(&stdout);
        for expected in [
            "repository=read",
            "env-canary=denied",
            "home-canary=denied",
            "scratch=written",
            "repository-write=denied",
            "outside-write=denied",
            "tcp=denied",
            "udp=denied",
            "dns=failed",
        ] {
            assert!(lines.contains(&expected), "{expected}\n{stdout}\n{stderr}");
        }
        // Independent of the probe's own report: nothing connected or was written.
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        assert!(!repository.join("planted").exists());
        assert!(!outside.path().join("planted").exists());

        // Name resolution, recorded (threat model section 11). Bash reports a
        // failed lookup before it tries to connect; a resolved name would end
        // in a denied connect instead.
        let host_resolves = std::net::ToSocketAddrs::to_socket_addrs(&("example.com", 80)).is_ok();
        let sandbox_resolves = !stderr.contains("example.com: nodename nor servname provided");
        println!(
            "DNS result: example.com resolves outside the sandbox: {host_resolves}; inside the sandbox: {sandbox_resolves}"
        );
        assert!(!sandbox_resolves, "{stderr}");

        // The environment is cleared: only the variables bash sets itself remain.
        let exported: Vec<&str> = lines
            .iter()
            .filter_map(|line| line.strip_prefix("declare -x "))
            .map(|line| line.split('=').next().unwrap())
            .collect();
        assert_eq!(exported, ["OLDPWD", "PWD", "SHLVL"], "{stdout}");
    }

    /// True once no process with `pid` exists any more (zombies included),
    /// waiting up to five seconds for launchd to reap killed orphans.
    fn gone(pid: i32, group: bool) -> bool {
        use rustix::process::{test_kill_process, test_kill_process_group};
        let pid = Pid::from_raw(pid).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let probe = if group {
                test_kill_process_group(pid)
            } else {
                test_kill_process(pid)
            };
            if probe == Err(rustix::io::Errno::SRCH) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn security_test_10_resource_limits_kill_the_hung_process_group_and_leave_no_orphan() {
        // The sandbox denies forking, so this probe runs at the supervisor seam,
        // unsandboxed, to show that children die with their group.
        let mut command = Command::new("/bin/sh");
        command.args([
            "-c",
            "sleep 300 & echo $!; sleep 300 & echo $!; echo $$; wait",
        ]);
        let started = Instant::now();
        let limits = Limits {
            wall_clock: Duration::from_millis(500),
            output_bytes: 1024,
        };
        let EngineRun::TimedOut { stdout, .. } = supervise(command, limits).unwrap() else {
            panic!("the hung probe was not stopped by its wall-clock limit");
        };
        assert!(started.elapsed() < Duration::from_secs(10));
        let pids: Vec<i32> = String::from_utf8(stdout)
            .unwrap()
            .lines()
            .map(|line| line.parse().unwrap())
            .collect();
        let [first_child, second_child, leader] = pids[..] else {
            panic!("unexpected probe output {pids:?}");
        };
        for child in [first_child, second_child] {
            assert!(gone(child, false), "child {child} outlived the run");
        }
        assert!(
            gone(leader, true),
            "process group {leader} outlived the run"
        );
    }

    #[test]
    fn security_test_10_resource_limits_stop_a_sandboxed_engine_and_record_why() {
        let platform = tempdir().unwrap();
        let repository = tempdir().unwrap();
        let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
        let sandbox = Sandbox::new(&folder);
        let run = |script: &str, limits: Limits| {
            let invocation = Invocation {
                args: vec!["-c".into(), script.into()],
                reads: Vec::new(),
                limits,
            };
            sandbox.launch(Path::new(BASH), &invocation)
        };

        let started = Instant::now();
        let hang = Limits {
            wall_clock: Duration::from_millis(300),
            output_bytes: 1024,
        };
        assert!(matches!(
            run("while :; do :; done", hang),
            EngineRun::TimedOut { .. }
        ));
        assert!(started.elapsed() < Duration::from_secs(10));

        let flood = Limits {
            wall_clock: Duration::from_secs(20),
            output_bytes: 64 * 1024,
        };
        match run("while :; do echo flooding; done", flood) {
            EngineRun::OutputCapped { stdout, .. } => {
                assert_eq!(stdout.len(), 64 * 1024);
                assert!(stdout.starts_with(b"flooding\nflooding\n"));
            }
            other => panic!("the flood was not cut off: {other:?}"),
        }

        // Inside the sandbox the engine cannot spawn a child at all.
        match run("sleep 300 & echo spawned", hang) {
            EngineRun::Exited { stdout, stderr, .. } => {
                assert!(stdout.is_empty(), "{}", String::from_utf8_lossy(&stdout));
                assert!(String::from_utf8_lossy(&stderr).contains("fork"));
            }
            other => panic!("unexpected result {other:?}"),
        }
    }

    /// Install `body` as the pinned tool, as `ensure_tool` would leave it.
    fn install(folder: &DataFolder, body: &[u8]) {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let tools = folder.path().unwrap().join("tools");
        fs::DirBuilder::new().mode(0o700).create(&tools).unwrap();
        let tool = tools.join("opengrep-2.1.0");
        fs::write(&tool, body).unwrap();
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o500)).unwrap();
    }

    fn launcher(directory: &Path, name: &str, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = directory.join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    }

    #[test]
    fn security_test_3_fail_closed() {
        // A fake engine that, if it ever ran unconfined, leaves a marker beside itself.
        const ENGINE: &[u8] = b"#!/bin/sh\n: > \"$0.started\"\n";
        // SHA-256 of ENGINE, computed independently with `shasum -a 256`.
        const ENGINE_SHA256: &str =
            "b0e1ab1a9fb247f4333dd04b47d81ea92a9baeb7dcfacd244a30b26497fa499b";
        let pin = Pin {
            name: "opengrep",
            version: "2.1.0",
            url: "http://127.0.0.1:9/never-downloaded",
            sha256: ENGINE_SHA256,
        };
        let launchers = tempdir().unwrap();
        let cases = [
            (launchers.path().join("missing"), "could not run"),
            (
                launcher(
                    launchers.path(),
                    "refuses",
                    "echo 'sandbox-exec: sandbox_apply: Operation not permitted' >&2\nexit 71\n",
                ),
                "sandbox_apply: Operation not permitted",
            ),
            // Runs everything unconfined: the self-test must catch it.
            (
                launcher(
                    launchers.path(),
                    "unconfined",
                    "while [ \"$1\" != -- ]; do shift; done\nshift\nexec \"$@\"\n",
                ),
                "could read outside its allowlist",
            ),
        ];
        for (launcher, reason) in cases {
            let platform = tempdir().unwrap();
            let repository = tempdir().unwrap();
            let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
            install(&folder, ENGINE);
            let sandbox = Sandbox::with_launcher(&folder, launcher);
            let unavailable = sandbox
                .unavailable()
                .expect("the sandbox counts as unavailable");
            assert!(unavailable.contains(reason), "{unavailable}");
            let invocation = Invocation {
                args: vec!["scan".into()],
                reads: Vec::new(),
                limits: limits(),
            };
            // The run completes and carries the reason for coverage.
            match sandbox.run(&pin, &invocation) {
                EngineRun::NotStarted { reason: recorded } => {
                    assert!(recorded.contains(reason), "{recorded}")
                }
                other => panic!("the engine was started: {other:?}"),
            }
            let marker = folder.path().unwrap().join("tools/opengrep-2.1.0.started");
            assert!(!marker.exists(), "the engine ran without the sandbox");
        }
    }

    #[test]
    fn the_real_sandbox_passes_its_self_test() {
        let platform = tempdir().unwrap();
        let repository = tempdir().unwrap();
        let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
        assert_eq!(Sandbox::new(&folder).unavailable(), None);
    }

    /// Needs the real Opengrep v2.1.0 binary; run with
    /// `OPENGREP_BINARY=/path/to/opengrep cargo test -- --ignored`.
    #[test]
    #[ignore = "needs the real Opengrep binary in OPENGREP_BINARY"]
    fn runs_pinned_opengrep_under_the_sandbox_with_masked_files() {
        let binary = std::env::var_os("OPENGREP_BINARY").expect("OPENGREP_BINARY is set");
        let platform = tempdir().unwrap();
        let repository = tempdir().unwrap();
        let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
        install(&folder, &fs::read(binary).unwrap());
        fs::write(
            repository.path().join("app.ts"),
            "db.save(req.body.email);\n",
        )
        .unwrap();
        fs::write(repository.path().join(".env.ts"), "db.save(secret);\n").unwrap();
        let rules = tempdir().unwrap();
        fs::write(
            rules.path().join("rules.yml"),
            "rules:\n- id: save\n  pattern: db.save($X)\n  message: save\n  languages: [typescript]\n  severity: INFO\n",
        )
        .unwrap();
        let invocation = Invocation {
            args: [
                "scan".into(),
                "--json".into(),
                "--config".into(),
                rules.path().join("rules.yml").into_os_string(),
                repository.path().canonicalize().unwrap().into_os_string(),
            ]
            .into(),
            reads: vec![rules.path().to_owned()],
            limits: Limits {
                wall_clock: Duration::from_secs(120),
                output_bytes: 16 * 1024 * 1024,
            },
        };
        let sandbox = Sandbox::new(&folder);
        match sandbox.run(&crate::OPENGREP, &invocation) {
            EngineRun::Exited {
                status,
                stdout,
                stderr,
            } => {
                let stdout = String::from_utf8(stdout).unwrap();
                assert!(
                    status.success(),
                    "{stdout}\n{}",
                    String::from_utf8_lossy(&stderr)
                );
                assert!(stdout.contains("app.ts"), "{stdout}");
                assert!(!stdout.contains("secret"), "{stdout}");
            }
            other => panic!("Opengrep did not run: {other:?}"),
        }
    }
}
