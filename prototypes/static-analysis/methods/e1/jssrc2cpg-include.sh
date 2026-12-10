#!/bin/sh
# Invoke inside the caller's no-network sandbox with corpus read-only and writable tmp/output.
set -eu
: "${JAVA_HOME:?}" "${JOERN_CLI:?}" "${SA_INCLUDE_TOOLS:?}" "${SA_INCLUDE_LIST:?}"
test -r "$SA_INCLUDE_LIST"
export ASTGEN_BIN="$SA_INCLUDE_TOOLS/astgen-listed"
test -x "$ASTGEN_BIN"
test -f "$SA_INCLUDE_TOOLS/classes/io/joern/jssrc2cpg/utils/AstGenRunner.class"
test -f "$SA_INCLUDE_TOOLS/classes/io/joern/jssrc2cpg/passes/ConfigPass.class"
launcher="$JOERN_CLI/frontends/jssrc2cpg/lib/io.joern.jssrc2cpg-4.0.705-launcher.jar"
exec "$JAVA_HOME/bin/java" -XX:+UseG1GC -XX:CompressedClassSpaceSize=128m \
    "-Dlog4j.configurationFile=$JOERN_CLI/conf/log4j2.xml" \
    -cp "$SA_INCLUDE_TOOLS/classes:$launcher" io.joern.jssrc2cpg.Main \
    --exclude-regex '.*\.[eE][jJ][sS]' "$@"
