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
MAX_TURNS = 60            # safety ceiling, not a measured cap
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
CODE_EXT = (".ts", ".tsx", ".js", ".jsx")     # same line definition as the E1/E2 protocol
SKIP_DIRS = {"node_modules", ".git", ".next", "dist", "build", "out", "coverage", ".turbo"}
CHANGE_MAX_LINES = 400

# --- Billing gate -----------------------------------------------------------
# Any of these in the environment means a route other than the subscription login.
FORBIDDEN_ENV_PREFIXES = ("ANTHROPIC_", "CLAUDE_CODE_USE_", "AWS_BEARER_TOKEN_BEDROCK")
FORBIDDEN_ENV_NAMES = {"CLAUDE_CODE_OAUTH_TOKEN", "CLAUDE_CONFIG_DIR"}
FORBIDDEN_SETTINGS_KEYS = {"apiKeyHelper", "awsAuthRefresh", "awsCredentialExport", "forceLoginGatewayUrl"}
SETTINGS_FILES = [
    "~/.claude/settings.json",
    "~/.claude/settings.local.json",
    "/Library/Application Support/ClaudeCode/managed-settings.json",
]
ANTHROPIC_PROFILE_DIR = "~/.config/anthropic/configs"
OWNER_CONFIRMATION = os.path.join(E5_HOME, "owner-confirmation.json")
REQUIRED_AUTH_METHOD = "claude.ai"
# init.apiKeySource values accepted as "no API key" (second line of defence; confirmed at RC2).
INIT_OK_KEY_SOURCES = {"none", None}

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
