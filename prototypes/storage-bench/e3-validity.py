"""E3 validity check of one output file (protocol S3): exit 2 if the run is invalid.

Invalid (benchmark defect, never a candidate failure): a D2 window that failed its validity
assertions, a crash run with invalid trials or a failed chain calibration, or an action error.
Gate failures are data and do not stop the matrix.
Run: python3 -I e3-validity.py <file.json>
"""
import json
import sys

d = json.load(open(sys.argv[1]))
reasons = []
if d.get("error"):
    reasons.append("action error: " + str(d["error"])[:300])
if d.get("invalid"):
    reasons.append("invalid: " + json.dumps(d["invalid"]))
if "invalid_trials" in d and d["invalid_trials"]:
    reasons.append("crash: %d invalid trials; calibration %s" % (d["invalid_trials"], json.dumps({k: d.get("calibration", {}).get(k) for k in ("acked_in_1_5_s", "margin", "ok")})))
if reasons:
    print("INVALID " + sys.argv[1] + ": " + "; ".join(reasons))
    sys.exit(2)
print("valid " + sys.argv[1])
