"""Zero-spend gate. It fails closed: anything inconclusive refuses.

gate(cwd) returns a Cleared object holding the only environment, executable and working
directory that run.py may use, for the status check and for the generating run alike.
run.launch() accepts nothing else.

Checks:
1. A STOP marker from an earlier invalid attempt refuses everything.
2. The owner confirmation states that paid extra usage is disabled and names an approved
   account identifier and an organisation identifier (non-empty strings).
3. The child environment is constructed from an allow-list (PATH, HOME, TERM, locale);
   nothing else is inherited from the parent.
4. No settings file, managed fragment or managed preference sets a key helper, gateway,
   policy helper, a non-claude.ai login method, or a provider or credential variable.
5. No Anthropic profile files exist.
6. `claude auth status --json`, run with that environment, executable and directory,
   exits 0 and shows loggedIn true, authMethod claude.ai, apiProvider firstParty, a non-empty
   subscriptionType, and email and orgId equal to the owner-approved values. Auth status has
   no apiKeySource field; the init event must show apiKeySource "none" (second line).

Usage: python3 billing_gate.py [CWD]   (exit 0 = a launch would be allowed)
"""
import json
import os
import shutil
import subprocess
import sys

import e5conf as C

_ISSUER = object()


class Refused(Exception):
    pass


class Cleared:
    """Proof that the gate passed. Only gate() can make a valid one."""

    def __init__(self, issuer, env, exe, cwd, status):
        self.valid = issuer is _ISSUER
        self.env, self.exe, self.cwd, self.status = env, exe, cwd, status


def is_cleared(obj):
    return isinstance(obj, Cleared) and obj.valid


def check_stop(marker):
    if os.path.exists(marker):
        with open(marker) as f:
            raise Refused("STOP marker present (%s): %s" % (marker, f.read().strip()))


def load_confirmation(path):
    try:
        with open(path) as f:
            conf = json.load(f)
    except (OSError, ValueError) as e:
        raise Refused("owner confirmation missing or unreadable (%s): %s" % (path, e))
    if conf.get("extra_usage_disabled") is not True:
        raise Refused("owner has not confirmed that paid extra usage is disabled")
    ap = conf.get("approved_auth")
    if not isinstance(ap, dict):
        raise Refused("owner confirmation lacks approved_auth")
    for k in C.APPROVED_IDENTITY_KEYS:
        if not (isinstance(ap.get(k), str) and ap[k].strip()):
            raise Refused("approved_auth lacks a non-empty %r" % k)
    return conf


def child_env(parent, exe):
    env = {k: parent[k] for k in C.ENV_ALLOW if parent.get(k)}
    if "HOME" not in env:
        raise Refused("HOME is not set")
    env["PATH"] = os.path.dirname(exe) + ":" + C.BASE_PATH
    return env


def _forbidden_env_keys(block):
    return sorted(k for k in block if k.startswith(C.FORBIDDEN_ENV_PREFIXES))


def check_settings_data(data, where):
    if not isinstance(data, dict):
        raise Refused("%s is not a settings object" % where)
    hits = sorted(C.FORBIDDEN_SETTINGS_KEYS & set(data))
    bad_env = _forbidden_env_keys(data.get("env") or {})
    if bad_env:
        hits.append("env block sets " + ", ".join(bad_env))
    if data.get("forceLoginMethod") not in (None, "claudeai"):
        hits.append("forceLoginMethod=%s" % data.get("forceLoginMethod"))
    if hits:
        raise Refused("%s: %s" % (where, "; ".join(hits)))


def _load_json(path):
    try:
        with open(path) as f:
            return json.load(f)
    except (OSError, ValueError) as e:
        raise Refused("unreadable settings file %s: %s" % (path, e))


def check_settings(files, fragment_dir, plists, plist_reader):
    for p in files:
        p = os.path.expanduser(p)
        if os.path.exists(p):
            check_settings_data(_load_json(p), p)
    if os.path.isdir(fragment_dir):
        for name in sorted(os.listdir(fragment_dir)):
            if name.endswith(".json") and not name.startswith("."):
                p = os.path.join(fragment_dir, name)
                check_settings_data(_load_json(p), p)
    for p in plists:
        if os.path.exists(p):
            check_settings_data(plist_reader(p), p)


def read_plist(path):
    r = subprocess.run(["plutil", "-convert", "json", "-o", "-", path], capture_output=True, text=True)
    if r.returncode != 0:
        raise Refused("cannot read managed preferences %s" % path)
    return json.loads(r.stdout)


def check_profiles(profile_dir):
    d = os.path.expanduser(profile_dir)
    if os.path.isdir(d) and os.listdir(d):
        raise Refused("Anthropic profile files exist in %s; move them away for E5" % d)


def check_auth(status_json, exit_code, approved):
    if exit_code != 0:
        raise Refused("claude auth status exited %s (not logged in or failed)" % exit_code)
    try:
        st = json.loads(status_json)
    except ValueError:
        raise Refused("claude auth status did not return JSON")
    if not isinstance(st, dict):
        raise Refused("claude auth status is not an object")
    for k, v in C.AUTH_REQUIRED.items():
        if k not in st:
            raise Refused("auth status lacks %r (inconclusive)" % k)
        if st[k] != v or type(st[k]) is not type(v):
            raise Refused("auth status %s=%r, required %r" % (k, st[k], v))
    if not st.get(C.AUTH_SUBSCRIPTION_FIELD):
        raise Refused("auth status shows no subscription (%s)" % C.AUTH_SUBSCRIPTION_FIELD)
    for k in C.APPROVED_IDENTITY_KEYS:
        if k not in st:
            raise Refused("auth status lacks %r (inconclusive)" % k)
        if st[k] != approved[k]:
            raise Refused("auth status %r differs from the approved account" % k)
    return st


def run_auth_status(exe, env, cwd):
    p = subprocess.run([exe, "auth", "status", "--json"], env=env, cwd=cwd,
                       capture_output=True, text=True, timeout=60)
    return p.stdout, p.returncode


def gate(cwd, parent_env=None, settings=None, fragment_dir=None, plists=None, plist_reader=read_plist,
         profile_dir=None, which=shutil.which, auth_runner=run_auth_status):
    check_stop(C.home_path("STOP"))   # always the one experiment home
    conf = load_confirmation(C.home_path("owner-confirmation.json"))
    exe = which(C.CLAUDE_BIN)
    if not exe:
        raise Refused("claude executable not found")
    exe = os.path.realpath(exe)
    env = child_env(dict(os.environ) if parent_env is None else parent_env, exe)
    check_settings(C.SETTINGS_FILES if settings is None else settings,
                   C.MANAGED_FRAGMENT_DIR if fragment_dir is None else fragment_dir,
                   C.MANAGED_PLISTS if plists is None else plists, plist_reader)
    check_profiles(profile_dir or C.ANTHROPIC_PROFILE_DIR)
    if not os.path.isdir(cwd):
        raise Refused("working directory %s does not exist" % cwd)
    out, code = auth_runner(exe, env, cwd)
    status = check_auth(out, code, conf["approved_auth"])
    return Cleared(_ISSUER, env, exe, cwd, status)


def check_init(event, cli_version):
    """Second line: a complete system/init event with the exact model ID and the exact CLI
    version recorded at freeze. Returns a problem string or None."""
    if not isinstance(event, dict) or event.get("type") != "system" or event.get("subtype") != "init":
        return "not an init event"
    if not cli_version:
        return "no frozen CLI version to check init against"
    for k in ("model", "tools", "apiKeySource", "claude_code_version"):
        if k not in event:
            return "init lacks %r" % k
    if event["apiKeySource"] not in C.INIT_KEY_SOURCES:
        return "init apiKeySource=%r" % event["apiKeySource"]
    if event["model"] != C.MODEL:
        return "init model=%r" % event["model"]
    if event["claude_code_version"] != cli_version:
        return "init CLI version %r, frozen %r" % (event["claude_code_version"], cli_version)
    tools = event["tools"]
    if not isinstance(tools, list):
        return "init tools is not a list"
    extra, missing = set(tools) - C.INIT_TOOLS_ALLOWED, C.INIT_TOOLS_REQUIRED - set(tools)
    if extra or missing:
        return "init tools: unexpected %s, missing %s" % (sorted(extra), sorted(missing))
    return None


def check_rate_event(event):
    """Third line: every rate_limit_event must show no paid overage. Fails closed:
    isUsingOverage must be present and false, and overageStatus must be "rejected"."""
    info = event.get("rate_limit_info") if isinstance(event, dict) else None
    if not isinstance(info, dict):
        return "rate_limit_event without rate_limit_info"
    if info.get("isUsingOverage") is not False:
        return "rate_limit_event isUsingOverage=%r" % info.get("isUsingOverage")
    if info.get("overageStatus") != "rejected":
        return "rate_limit_event overageStatus=%r" % info.get("overageStatus")
    return None


def window_rejected(event):
    """True if a rate_limit_event says the subscription window rejected the request."""
    info = event.get("rate_limit_info") if isinstance(event, dict) else None
    if not isinstance(info, dict):
        return False
    windows = info.get("unifiedWindows") or {}
    return info.get("status") == "rejected" or any(
        isinstance(w, dict) and w.get("status") == "rejected" for w in windows.values())


def five_hour(event):
    """(utilisation, resetsAt) of the five-hour window from a rate_limit_event, or None."""
    w = ((event.get("rate_limit_info") or {}).get("unifiedWindows") or {}).get("five_hour") or {}
    if isinstance(w.get("utilization"), (int, float)) and isinstance(w.get("resetsAt"), (int, float)):
        return float(w["utilization"]), float(w["resetsAt"])
    return None


if __name__ == "__main__":
    try:
        gate(sys.argv[1] if len(sys.argv) > 1 else os.getcwd())
    except Refused as e:
        print("REFUSED: " + str(e), file=sys.stderr)
        sys.exit(2)
    print("gate passed")
