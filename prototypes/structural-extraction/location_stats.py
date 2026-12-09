"""Location precision stats over the sample (throwaway, research #42).

Counts, per language: call sites the direct extractor resolves to in-repo targets, the
(caller, target) edges they collapse to (Graphify's granularity), and how many lines hold
more than one call (where a start line alone cannot tell call sites apart).

Usage: python -I location_stats.py <union.json>
"""
import collections, json, sys

u = json.load(open(sys.argv[1]))
agg = collections.defaultdict(lambda: collections.Counter())
for f, v in u.items():
    lang, d = v["lang"], v["d"]
    sites = d["sites_list"]
    a = agg[lang]
    a["files"] += 1
    a["call sites (all)"] += len(sites)
    resolved = [s for s in sites if s[3]]
    a["call sites resolved in-repo"] += len(resolved)
    a["distinct (caller,target) edges"] += len({(s[2], s[3]) for s in resolved})
    per_line = collections.Counter(s[0] for s in sites)
    a["lines with >1 call"] += sum(1 for n in per_line.values() if n > 1)
    a["call sites on such lines"] += sum(n for n in per_line.values() if n > 1)
    a["graphify call edges (in-repo)"] += len(v["g"]["calls"])
for lang, a in sorted(agg.items()):
    print(lang, dict(a))
