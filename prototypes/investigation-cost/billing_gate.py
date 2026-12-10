"""Zero-spend gate, run before every launch. Any inconclusive check refuses.

1. The owner's confirmation file exists and states that paid extra usage is disabled.
2. No API-key, auth-token, provider, base-URL or config-dir variable is in the environment.
3. No settings file sets a key helper, provider credential or a forbidden env variable.
4. No Anthropic profile files exist (a federation profile outranks the subscription login).
5. `claude auth status --json` (non-generating) exits 0, reports authMethod "claude.ai",
   and matches the identity fields the owner approved.

The init event of each run is checked again by run.py (second line).
Usage: python3 billing_gate.py   (exit 0 = launch allowed)
"""
import json
import os
import subprocess
import sys

import e5conf as C


class Refused(Exception):
    pass


def check_env(env):
    bad = sorted(k for k in env
                 if k.startswith(C.FORBIDDEN_ENV_PREFIXES) or k in C.FORBIDDEN_ENV_NAMES)
    if bad:
        raise Refused("forbidden environment variables present: " + ", ".join(bad))


def check_settings(paths):
    for p in paths:
        p = os.path.expanduser(p)
        if not os.path.exists(p):
            continue
        try:
            with open(p) as f:
                data = json.load(f)
        except (OSError, ValueError) as e:
            raise Refused("unreadable settings file %s: %s" % (p, e))
        hits = sorted(C.FORBIDDEN_SETTINGS_KEYS & set(data))
        envblock = data.get("env") or {}
        try:
            check_env(envblock)
        except Refused as e:
            hits.append("env block: " + str(e))
        if data.get("forceLoginMethod") not in (None, "claudeai"):
            hits.append("forceLoginMethod=%s" % data.get("forceLoginMethod"))
        if hits:
            raise Refused("settings file %s: %s" % (p, "; ".join(hits)))


def check_profiles(profile_dir):
    d = os.path.expanduser(profile_dir)
    if os.path.isdir(d) and os.listdir(d):
        raise Refused("Anthropic profile files exist in %s; move them away for E5" % d)


def load_confirmation(path):
    try:
        with open(path) as f:
            conf = json.load(f)
    except (OSError, ValueError) as e:
        raise Refused("owner confirmation missing or unreadable (%s): %s" % (path, e))
    if conf.get("extra_usage_disabled") is not True:
        raise Refused("owner has not confirmed that paid extra usage is disabled")
    if not isinstance(conf.get("approved_auth"), dict) or not conf["approved_auth"]:
        raise Refused("owner confirmation lacks the approved auth-status identity fields")
    return conf


def check_auth(status_json, exit_code, approved):
    if exit_code != 0:
        raise Refused("claude auth status exited %s (not logged in)" % exit_code)
    try:
        st = json.loads(status_json)
    except ValueError:
        raise Refused("claude auth status did not return JSON")
    if st.get("authMethod") != C.REQUIRED_AUTH_METHOD:
        raise Refused("authMethod is %r, not %r" % (st.get("authMethod"), C.REQUIRED_AUTH_METHOD))
    for k, v in approved.items():
        if k not in st:
            raise Refused("auth status lacks approved field %r (inconclusive)" % k)
        if st[k] != v:
            raise Refused("auth status field %r differs from the approved account" % k)
    return st


def run_auth_status(env):
    p = subprocess.run([C.CLAUDE_BIN, "auth", "status", "--json"], env=env,
                       capture_output=True, text=True, timeout=60)
    return p.stdout, p.returncode


def gate(env=None, settings=None, profile_dir=None, confirmation=None, auth_runner=run_auth_status):
    env = dict(os.environ) if env is None else env
    conf = load_confirmation(confirmation or C.OWNER_CONFIRMATION)
    check_env(env)
    check_settings(C.SETTINGS_FILES if settings is None else settings)
    check_profiles(profile_dir or C.ANTHROPIC_PROFILE_DIR)
    out, code = auth_runner(env)
    return check_auth(out, code, conf["approved_auth"])


def check_init(event):
    """Second line: the stream's init event. Returns a problem string or None."""
    src = event.get("apiKeySource")
    if src not in C.INIT_OK_KEY_SOURCES:
        return "init apiKeySource=%r" % src
    if event.get("model") not in (C.MODEL, None) and not str(event.get("model", "")).startswith(C.MODEL):
        return "init model=%r" % event.get("model")
    tools = set(event.get("tools") or [])
    extra = tools - {"Read", "Grep", "Glob", "StructuredOutput", "EndConversation"}
    if extra:
        return "unexpected tools: " + ", ".join(sorted(extra))
    return None


if __name__ == "__main__":
    try:
        gate()
    except Refused as e:
        print("REFUSED: " + str(e), file=sys.stderr)
        sys.exit(2)
    print("gate passed")
