#!/bin/sh
set -eu
arm=$(CDPATH= cd -- "$(dirname "$0")" && pwd)
tools=${SA_TOOLS:-/Users/danielrispler/work/appintel-e12-tools}
jdk="$tools/jdk/jdk-21.0.13.1+2/Contents/Home"
lib="$tools/joern/joern-cli/lib/*"
mkdir -p "$arm/target"
src="$arm/target/TaskCreator.upstream"
if [ ! -f "$src" ]; then
  curl -fsSL https://raw.githubusercontent.com/joernio/joern/v4.0.705/dataflowengineoss/src/main/scala/io/joern/dataflowengineoss/queryengine/TaskCreator.scala -o "$src.download"
  mv "$src.download" "$src"
fi
python3 -IB "$arm/observe.py" "$src" "$arm/target/TaskCreator.scala"
exec "$jdk/bin/java" -cp "$lib" dotty.tools.dotc.Main -classpath "$lib" -d "$arm/target" "$arm"/*.scala "$arm/target/TaskCreator.scala"
