#!/usr/bin/env bash
# On-demand path: talk to a running `joern --server` on localhost (started separately, with auth).
# Loads one saved CPG once, then times repeated targeted queries.
#   joern -J-Xmx8g --server --server-host 127.0.0.1 --server-port 18089 \
#         --server-auth-username appintel --server-auth-password <pw>
# usage: server_query.sh <cpg.bin> [port] [user:password]
set -euo pipefail
cpg=$1; port=${2:-18089}; auth=${3:-appintel:localtest}
url="http://127.0.0.1:$port/query-sync"

q() {  # POST one CPGQL query; print HTTP time and the JSON response (success, stdout, uuid)
  local body
  body=$(python3 -I -c 'import json,sys; print(json.dumps({"query": sys.argv[1]}))' "$1")
  curl -s -u "$auth" -X POST -H 'Content-Type: application/json' -d "$body" \
       -w '\nHTTP %{http_code} time_s=%{time_total}\n' "$url"
}

for i in $(seq 1 90); do
  if curl -s -o /dev/null -u "$auth" -X POST -H 'Content-Type: application/json' -d '{"query":"1"}' "$url"; then
    echo "server ready after ~${i}s"; break; fi
  sleep 1
done

echo "== load CPG"
q "importCpg(\"$cpg\")"
echo "== engine context (once per session)"
q 'import io.joern.dataflowengineoss.queryengine.{EngineConfig, EngineContext}; import io.joern.dataflowengineoss.DefaultSemantics; val appintelCtx: EngineContext = EngineContext(DefaultSemantics(), EngineConfig(maxCallDepth = 4))'
# J2 hypothesis: does the true-client-ip header reach user.update in saveLoginIp.ts? Return JSON text.
J2='{ val src = cpg.method.filter(_.filename == "routes/saveLoginIp.ts").ast.isCall.code("req.headers.*true-client-ip.*").l; val snk = cpg.call.name("update").filter(_.method.filename == "routes/saveLoginIp.ts").argument.l; val fl = snk.reachableByFlows(src)(using appintelCtx).l; fl.take(1).map(p => p.elements.collect { case e: io.shiftleft.codepropertygraph.generated.nodes.CfgNode => s"${e.method.filename}:${e.lineNumber.getOrElse(-1)}" }.mkString("[\"", "\",\"", "\"]")).headOption.getOrElse("[]") }'
for n in 1 2 3; do echo "== J2 query run $n"; q "$J2"; done
echo "== a non-flow query (method count)"
q 'cpg.method.size'
