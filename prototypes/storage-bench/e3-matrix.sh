#!/bin/sh
# E3 counted matrix (protocol revision 5, section 10 order; D3 last and cut first). Stops at the
# first invalid run (S3) and prints STOP. Gate failures are data and do not stop it.
# Output: results-e3/ (never results/). Log: results-e3/matrix.log
cd "$(dirname "$0")"
B=./target/release/storage-bench
O=results-e3
L="$O/matrix.log"
step() {
  name="$1"; file="$2"; shift 2
  s=$(date +%s)
  echo "== $(date '+%H:%M:%S') $name" >> "$L"
  /usr/bin/caffeinate -i "$B" e3 "$@" --out "$O" >> "$O/logs/$name.log" 2>&1
  rc=$?
  e=$(date +%s)
  echo "   exit=$rc $((e - s))s" >> "$L"
  case "$rc" in 0|3) ;; *) echo "STOP: $name exited $rc" >> "$L"; exit 2 ;; esac
  if [ -n "$file" ]; then
    if [ ! -f "$file" ]; then echo "STOP: $name produced no $file" >> "$L"; exit 2; fi
    python3 -I e3-validity.py "$file" >> "$L" || { echo "STOP at $name" >> "$L"; exit 2; }
  fi
}
mkdir -p "$O/logs"
echo "== matrix start $(date) harness $(git rev-parse HEAD)" >> "$L"
# 2. fixtures and the process tests at L
step fixture-sqlite-L "" fixture --size L --cand sqlite
step fixture-pg-L "" fixture --size L --cand pg
for r in 0 1 2; do
  if [ $r = 1 ]; then A=pg; Bc=sqlite; else A=sqlite; Bc=pg; fi
  step cli-$A-L-run$r "$O/cli/L-$A-full-run$r.json" cli --size L --cand $A --rep $r
  step cli-$Bc-L-run$r "$O/cli/L-$Bc-full-run$r.json" cli --size L --cand $Bc --rep $r
done
step crash-sqlite-L "$O/crash/L-sqlite-full-run0.json" crash --size L --cand sqlite --rep 0
step crash-pg-L "$O/crash/L-pg-full-run0.json" crash --size L --cand pg --rep 0
for r in 0 1 2; do
  if [ $r = 1 ]; then A=pg; Bc=sqlite; else A=sqlite; Bc=pg; fi
  step cold-$A-L-run$r "$O/coldstart/L-$A-full-run$r.json" cold --size L --cand $A --rep $r
  step cold-$Bc-L-run$r "$O/coldstart/L-$Bc-full-run$r.json" cold --size L --cand $Bc --rep $r
done
# 3./4. P1-P5 blocks, L then Cal.com, alternating order
for size in L R; do
  tag=$size; [ $size = R ] && tag=calcom
  for r in 0 1 2; do
    if [ $r = 1 ]; then A=pg; Bc=sqlite; else A=sqlite; Bc=pg; fi
    step run-$A-$tag-rep$r "$O/raw/$tag-$A-full-rep$r.json" run --size $size --cand $A --rep $r
    step run-$Bc-$tag-rep$r "$O/raw/$tag-$Bc-full-rep$r.json" run --size $size --cand $Bc --rep $r
  done
done
# 5. install and migration
step install-sqlite "$O/install/sqlite-run0.json" install --cand sqlite --rep 0
step install-pg "$O/install/pg-run0.json" install --cand pg --rep 0
step migrate-L "$O/migrate/L.json" migrate --size L --cand sqlite
# 6. the information-only NORMAL arm
step run-sqlite-normal-L-rep0 "$O/raw/L-sqlite-normal-rep0.json" run --size L --cand sqlite --sync normal --rep 0
# 7. D3: cut (not planned in the cap)
$B e3 summary --out "$O" >> "$O/logs/summary.log" 2>&1
echo "== matrix end $(date)" >> "$L"
echo DONE >> "$L"
