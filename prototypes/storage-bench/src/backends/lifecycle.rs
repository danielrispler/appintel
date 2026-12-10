//! E3 fix F9: the PostgreSQL lifecycle outcome (b) would own. `postgresql_embedded` is used only
//! to install the binaries; this module runs `initdb`, `pg_ctl` and `pg_controldata` itself.
//!
//! - The cluster lives under the platform data directory (`~/Library/Application Support/
//!   appintel-e3/<name>`, mode 0700), never inside an analysed repository.
//! - The server listens on a Unix socket only (`listen_addresses=''`) in a 0700 directory under
//!   `$TMPDIR`; local connections use `peer` authentication; TCP is rejected.
//! - Start and reuse happen under an exclusive file lock, so concurrent CLI processes start at
//!   most one server. A live server is reused only after its identity is checked.
//! - A stale `postmaster.pid` (dead PID, or a PID reused by another process) is detected.
//! - Nothing stops the server implicitly: there is no `Drop`; `stop` is explicit.
//! - A data directory whose system identifier differs from the one recorded at our `initdb`
//!   (for example a planted directory) is refused without being modified.

use anyhow::{bail, Context, Result};
use std::fs::{self, File};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

pub const PORT: u16 = 5432;
pub const DB: &str = "bench";

#[derive(Clone, Debug)]
pub struct Cluster {
    pub name: String,
    pub base: PathBuf,
    pub data: PathBuf,
    pub sock: PathBuf,
    pub bin: PathBuf,
    pub user: String,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct StartReport {
    /// "reused", "started" or "started_after_stale_pid"
    pub action: String,
    pub elapsed_s: f64,
}

/// Root of every E3 cluster: `$E3_APP_DIR`, else the macOS application-support directory.
pub fn app_dir() -> PathBuf {
    if let Ok(d) = std::env::var("E3_APP_DIR") {
        return PathBuf::from(d);
    }
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into())).join("Library").join("Application Support").join("appintel-e3")
}

/// `<install>/<version>/bin` as laid out by postgresql_embedded.
pub fn find_bin(install: &Path) -> Result<PathBuf> {
    for e in fs::read_dir(install).with_context(|| format!("read {}", install.display()))?.flatten() {
        let b = e.path().join("bin");
        if b.join("postgres").exists() {
            return Ok(b);
        }
    }
    bail!("no PostgreSQL binaries under {}", install.display())
}

fn mkdir_private(p: &Path) -> Result<()> {
    fs::create_dir_all(p)?;
    fs::set_permissions(p, fs::Permissions::from_mode(0o700))?;
    Ok(())
}

fn run(cmd: &mut Command) -> Result<String> {
    let out = cmd.output().with_context(|| format!("spawn {cmd:?}"))?;
    if !out.status.success() {
        bail!("{cmd:?} failed: {}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

pub fn pid_alive(pid: u32) -> bool {
    Command::new("kill").args(["-0", &pid.to_string()]).stderr(std::process::Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

impl Cluster {
    pub fn new(name: &str, bin: &Path) -> Cluster {
        let base = app_dir().join(name);
        let tmp = std::env::var("TMPDIR").unwrap_or_else(|_| "/tmp".into());
        let h = blake3::hash(base.to_string_lossy().as_bytes()).to_hex()[..8].to_string();
        Cluster {
            name: name.to_string(),
            data: base.join("data"),
            base,
            sock: PathBuf::from(tmp).join(format!("aie3-{h}")),
            bin: bin.to_path_buf(),
            user: std::env::var("USER").unwrap_or_else(|_| "postgres".into()),
        }
    }

    fn marker(&self) -> PathBuf {
        self.base.join("system_identifier")
    }

    /// The system identifier stored in the data directory's control file.
    pub fn control_identifier(&self) -> Result<String> {
        let out = run(Command::new(self.bin.join("pg_controldata")).arg("-D").arg(&self.data))?;
        out.lines().find_map(|l| l.strip_prefix("Database system identifier:").map(|v| v.trim().to_string())).context("pg_controldata: no system identifier")
    }

    /// Create a new cluster. Refuses if the data directory already exists.
    pub fn init(&self) -> Result<f64> {
        let t = Instant::now();
        if self.data.exists() {
            bail!("refusing to initialise over an existing data directory {}", self.data.display());
        }
        mkdir_private(&self.base)?;
        run(Command::new(self.bin.join("initdb")).arg("-D").arg(&self.data).args(["-U", &self.user, "--auth-local=peer", "--auth-host=reject", "-E", "UTF8", "--no-instructions"]))?;
        let mut conf = fs::OpenOptions::new().append(true).open(self.data.join("postgresql.conf"))?;
        use std::io::Write;
        writeln!(conf, "\n# appintel-e3\nfsync = on\nsynchronous_commit = on\nport = {PORT}\nunix_socket_permissions = 0700")?;
        fs::write(self.marker(), self.control_identifier()?)?;
        self.ensure_running()?;
        let mut c = postgres::Client::configure().host_path(&self.sock).port(PORT).user(&self.user).dbname("postgres").connect(postgres::NoTls)?;
        c.batch_execute(&format!("CREATE DATABASE {DB}"))?;
        Ok(t.elapsed().as_secs_f64())
    }

    /// Refuse a data directory we did not create (identifier differs from our marker).
    pub fn check_identity_offline(&self) -> Result<String> {
        let want = fs::read_to_string(self.marker()).with_context(|| format!("no marker for cluster {} (not created by us)", self.name))?;
        let got = self.control_identifier()?;
        if want.trim() != got {
            bail!("refusing data directory {}: system identifier {got} is not ours ({})", self.data.display(), want.trim());
        }
        Ok(got)
    }

    pub fn postmaster_pid(&self) -> Option<u32> {
        fs::read_to_string(self.data.join("postmaster.pid")).ok()?.lines().next()?.trim().parse().ok()
    }

    /// The PID runs a postmaster for this data directory (not a reused PID).
    fn is_our_postmaster(&self, pid: u32) -> bool {
        let Ok(out) = Command::new("ps").args(["-o", "command=", "-p", &pid.to_string()]).output() else { return false };
        let cmd = String::from_utf8_lossy(&out.stdout);
        cmd.contains("postgres") && cmd.contains(&*self.data.to_string_lossy())
    }

    pub fn connect(&self) -> Result<postgres::Client> {
        let c = postgres::Client::configure().host_path(&self.sock).port(PORT).user(&self.user).dbname(DB).connect(postgres::NoTls)?;
        Ok(c)
    }

    fn check_identity_online(&self, want: &str) -> Result<()> {
        let mut c = postgres::Client::configure().host_path(&self.sock).port(PORT).user(&self.user).dbname("postgres").connect(postgres::NoTls)?;
        let r = c.query_one("SELECT system_identifier::text, current_setting('data_directory') FROM pg_control_system()", &[])?;
        let (id, dir): (String, String) = (r.get(0), r.get(1));
        let ours = fs::canonicalize(&self.data)?;
        if id != want || fs::canonicalize(&dir).ok().as_deref() != Some(ours.as_path()) {
            bail!("the server on {} is not this cluster (identifier {id}, data directory {dir})", self.sock.display());
        }
        Ok(())
    }

    /// Reuse a live server of this cluster or start one, under an exclusive lock.
    pub fn ensure_running(&self) -> Result<StartReport> {
        let t = Instant::now();
        mkdir_private(&self.base)?;
        mkdir_private(&self.sock)?;
        let lock = File::create(self.base.join("lock"))?;
        // E3_NO_START_LOCK exists only for the self-test's negative control
        if std::env::var("E3_NO_START_LOCK").is_err() {
            lock.lock()?;
        }
        let want = self.check_identity_offline()?;
        let mut action = "started";
        if let Some(pid) = self.postmaster_pid() {
            if pid_alive(pid) && self.is_our_postmaster(pid) {
                self.check_identity_online(&want)?;
                return Ok(StartReport { action: "reused".into(), elapsed_s: t.elapsed().as_secs_f64() });
            }
            // dead PID, or a PID now used by another process: the lock file is stale
            fs::remove_file(self.data.join("postmaster.pid"))?;
            let _ = fs::remove_file(self.sock.join(format!(".s.PGSQL.{PORT}.lock")));
            action = "started_after_stale_pid";
        }
        let delay = std::env::var("E3_INJECT_START_DELAY_MS").ok().and_then(|v| v.parse::<u64>().ok());
        if let Some(ms) = delay {
            std::thread::sleep(std::time::Duration::from_millis(ms));
        }
        run(Command::new(self.bin.join("pg_ctl"))
            .arg("-D")
            .arg(&self.data)
            .arg("-l")
            .arg(self.base.join("server.log"))
            .args(["-w", "-t", "120", "-o"])
            .arg(format!("-k {} -c listen_addresses=''", self.sock.display()))
            .arg("start"))?;
        self.check_identity_online(&want)?;
        drop(lock);
        Ok(StartReport { action: action.into(), elapsed_s: t.elapsed().as_secs_f64() })
    }

    /// Stop this cluster's server. A recorded PID that is dead or not a postmaster for this
    /// directory is stale: nothing to stop. A live server on a directory we did not create is
    /// refused. The stop is verified.
    pub fn stop(&self) -> Result<()> {
        // nothing runs, but success is reported only for a directory that is ours
        let Some(pid) = self.postmaster_pid() else { return self.check_identity_offline().map(|_| ()) };
        if !pid_alive(pid) || !self.is_our_postmaster(pid) {
            return self.check_identity_offline().map(|_| ());
        }
        self.check_identity_offline()?;
        run(Command::new(self.bin.join("pg_ctl")).arg("-D").arg(&self.data).args(["-m", "fast", "-w", "-t", "120", "stop"]))?;
        if pid_alive(pid) && self.is_our_postmaster(pid) {
            bail!("server {pid} still running after stop");
        }
        Ok(())
    }

    /// A copy of this (stopped) cluster under another name, by APFS clone (`cp -c`).
    pub fn clone_to(&self, name: &str) -> Result<Cluster> {
        self.stop()?;
        let c = Cluster::new(name, &self.bin);
        c.destroy()?;
        mkdir_private(&c.base)?;
        run(Command::new("cp").arg("-cR").arg(&self.data).arg(&c.data))?;
        fs::copy(self.marker(), c.marker())?;
        let _ = fs::remove_file(c.data.join("postmaster.pid"));
        Ok(c)
    }

    pub fn destroy(&self) -> Result<()> {
        if self.data.exists() {
            // never delete a directory that is not ours, or whose server could not be stopped
            self.check_identity_offline().context("destroy refused: the data directory is not this cluster's")?;
            self.stop().context("destroy refused: the server could not be stopped")?;
        }
        if self.base.exists() {
            fs::remove_dir_all(&self.base)?;
        }
        if self.sock.exists() {
            fs::remove_dir_all(&self.sock)?;
        }
        Ok(())
    }

    /// Bytes in `pg_wal`.
    pub fn wal_bytes(&self) -> u64 {
        super::dir_size(&self.data.join("pg_wal"))
    }
}
