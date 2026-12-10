"""E5 constants. Everything the protocol freezes as a number lives here.

Protocol: docs/prototypes/investigation-cost-e5-protocol.md. Changing a value after
RC1 is an amendment and must be recorded in the protocol's amendment section.
"""
import os

# Where everything model-readable or run-specific lives: outside every git worktree.
E5_HOME = os.path.expanduser(os.environ.get("E5_HOME_DIR", "~/appintel-e5"))
CLAUDE_BIN = "claude"
MODEL = "claude-sonnet-5-5"
EFFORTS = ("medium", "high")
MAX_TURNS = 150           # the CLI's --max-turns; the CLI counts tool calls too, so this is generous
MAX_REQUESTS = 60         # our ceiling: main-model requests, counted live in the trace; hitting it is censored
UTIL_LIMIT = 0.50         # start a batch only if the five-hour window is below this utilisation
BATCH_GAP_S = 15 * 60     # minimum gap between batches
MAX_BUDGET_USD = "5"      # runaway guard on Claude Code's own estimate; not a zero-spend control
WALL_TIMEOUT_S = 20 * 60  # SIGINT after this; the run is recorded as censored
ITEM_CAP = 40             # mandatory items per run; larger lists are sampled deterministically

# Sonnet 5.5 list prices, USD per million tokens (docs/research/technical/claude-api-capabilities-and-cost.md, 3.1).
P_IN, P_W5, P_W1H, P_R, P_OUT = 2.00, 2.50, 4.00, 0.10, 10.00

# Repositories (E1/E2 protocol pins). R2's investigations run at the parent X of the selected change (freeze.py).
REPOS = {
    "R1": {"url": "https://github.com/digitalocean/sea-notes-saas-starter-kit",
           "commit": "c9385c6c71fdb69303a5629d88213cbddd3b723b"},
    "R2": {"url": "https://github.com/body-emad1223/ecommerce-platform",
           "commit": "e0611a5d924e410f0bba40422eeb4a4e22c89d29"},
}
CODE_EXT = (".ts", ".tsx", ".js", ".jsx")
SKIP_DIRS = {"node_modules", ".git", ".next", "dist", "build", "out", "coverage", ".turbo"}
# Test code is not part of the priced workload (items and line counts exclude it).
TEST_DIRS = {"__tests__", "__mocks__", "test", "tests", "e2e", "cypress", "playwright"}
TEST_FILE = r"\.(test|spec|e2e)\.(ts|tsx|js|jsx)$"
# Removed from every model-readable export: credential-bearing files.
SECRET_FILES = r"(^|/)(\.env(\..*)?|.*\.(pem|key|p12|pfx|keystore|jks)|id_(rsa|dsa|ecdsa|ed25519)(\.pub)?|\.npmrc|\.pypirc|\.netrc|credentials(\..*)?|.*service[-_]account.*\.json)$"
SECRET_KEEP = r"(^|/)\.env\.(example|sample|template)$"
CHANGE_MAX_LINES = 400
# Runs whose invalidation by the frozen change sets f (fixed denominator, protocol section 8).
INVALIDATION_RUNS = ("ARCH-R2-M1", "ARCH2-R2-M", "INV-R2-M", "FLOW-R2-M1", "GDPR-R2-M")
# Reference sizes for constant fallback units (about R2's server component and application).
REF_COMPONENT_LINES, REF_APP_LINES = 15000, 40000

# --- Billing gate (fails closed) -----------------------------------------------
# The child process gets only these variables from the parent; nothing else is inherited.
# USER, LOGNAME and TMPDIR are needed for the macOS keychain login to be found (checked 2026-12-10).
ENV_ALLOW = ("HOME", "USER", "LOGNAME", "TMPDIR", "TERM", "LANG", "LC_ALL", "LC_CTYPE")
BASE_PATH = "/usr/bin:/bin:/usr/sbin:/sbin"
# Settings keys that select another credential, provider or endpoint.
FORBIDDEN_SETTINGS_KEYS = {"apiKeyHelper", "awsAuthRefresh", "awsCredentialExport", "forceLoginGatewayUrl",
                           "policyHelper", "otelHeadersHelper"}
FORBIDDEN_ENV_PREFIXES = ("ANTHROPIC_", "CLAUDE_CODE_", "AWS_", "GOOGLE_", "VERTEX_", "AZURE_")
SETTINGS_FILES = ["~/.claude/settings.json", "~/.claude/settings.local.json",
                  "/Library/Application Support/ClaudeCode/managed-settings.json"]
MANAGED_FRAGMENT_DIR = "/Library/Application Support/ClaudeCode/managed-settings.d"
MANAGED_PLISTS = ["/Library/Managed Preferences/com.anthropic.claudecode.plist",
                  "/Library/Managed Preferences/%s/com.anthropic.claudecode.plist" % os.environ.get("USER", "")]
ANTHROPIC_PROFILE_DIR = "~/.config/anthropic/configs"
def home_path(name):
    """A file in the one experiment home. Resolved at call time, so every component reads the
    same E5_HOME (tests repoint E5_HOME; nothing takes a separate home for generating paths)."""
    return os.path.join(E5_HOME, name)
MAX_LAUNCHES = 30
MAX_RATE_LIMITS = 2        # after this many subscription-limit attempts, E5 stops and reports
# `claude auth status --json` must show all of these (field names checked against the real output
# on 2026-12-10; a missing field refuses). Auth status has no apiKeySource; init carries it.
AUTH_REQUIRED = {"loggedIn": True, "authMethod": "claude.ai", "apiProvider": "firstParty"}
AUTH_SUBSCRIPTION_FIELD = "subscriptionType"     # must be present and non-empty
# The owner's approved identity: both fields required, non-empty, and equal in auth status.
APPROVED_IDENTITY_KEYS = ("email", "orgId")
# init event: required fields and accepted values (second line; apiKeySource is an assumption until RC2).
INIT_KEY_SOURCES = {"none"}
INIT_TOOLS_ALLOWED = {"Read", "Grep", "Glob", "StructuredOutput", "EndConversation"}
INIT_TOOLS_REQUIRED = {"Read", "Grep", "Glob"}
TERM_GRACE_S = 10

# --- Pricing assumptions for D -----------------------------------------------
# Proposal-tool net replacement (protocol section 8): low = one extra request at the end,
# high = one request per claim or question.
PROP_LOW = {"ack_tokens": 50}
PROP_HIGH = {"ack_tokens": 100, "framing_out": 150}
CENSORED_FACTOR_HC = 1.5   # a censored run's cost is a lower bound; the high corner multiplies it

# --- Size grid and counts (frozen) -------------------------------------------
GRID_K = (5, 4, 3)                       # order matters: more components first
GRID_L = (60000, 40000, 25000, 15000)    # then more lines
SAAS_LINES = 3600                         # recorded, never measured (benchmarks-and-ground-truth.md)
APP_TYPES = ("ARCH", "INV", "FLOW", "GDPR", "BUSPROC", "BIZCTX", "EXPLAIN", "FOLLOWUP")
COMPONENT_SCOPED = {"ARCH", "INV"}       # scope size = component lines; others = application lines
CONSTANT_TYPES = {"BIZCTX", "EXPLAIN"}


def counts(k, corner):
    """Investigations per application analysis. corner is 'mid' or 'hc' (high corner)."""
    hc = corner == "hc"
    if k == 1:  # saas-starter
        return {"ARCH": 1, "INV": 1, "FLOW": 3 if hc else 2, "GDPR": 5, "BUSPROC": 2 if hc else 1,
                "BIZCTX": 1, "EXPLAIN": 5 if hc else 2, "FOLLOWUP": 3 if hc else 2}
    return {"ARCH": k, "INV": k - 1, "FLOW": 5 if hc else 4, "GDPR": 5, "BUSPROC": 3 if hc else 2,
            "BIZCTX": 1, "EXPLAIN": 5 if hc else 2, "FOLLOWUP": 3 if hc else 2}


# Predeclared sensitivity (mid, high corner)
UNSAMPLED_GDPR_FACTOR = {"mid": 1.0, "hc": 1.5}   # Reqs 3, 6, 12, 13 priced from Req 9
UNRUN_CONSTANT_FRACTION = {"mid": 0.5, "hc": 1.0} # BIZCTX/EXPLAIN if not run: fraction of median core cost
RHO = {"mid": 0.2, "hc": 0.3}                     # uncached fraction of the stage 3 rerun with caching on
CAPI_FACTOR = {"mid": 1.0, "hc": 1.5}             # C_api versus D per application
A_MIN_HC = 3                                      # affected objectives per scenario, high-corner floor

# Budget and floors
BUDGET, RESERVE = 99.0, 15.0
D_TUNING, DEMO = 12.0, 5.0
FLOOR_APP, FLOOR_TASK = 8.0, 1.0
SAAS_SCENARIOS = ("S1", "S3", "S6")
PRIVATE_SCENARIOS = ("S2", "S4", "S5", "S7")
CUT_LADDER = ("L0 none", "L1 drop S3 and S5", "L2 C_api application analysis only", "L3 drop C_api")
EFFORT_EVIDENCE_GAIN, EFFORT_COST_RATIO = 1.20, 1.5
