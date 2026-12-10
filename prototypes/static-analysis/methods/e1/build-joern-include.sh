#!/bin/sh
# Build only the two file-selection overrides, outside the analysed tree.
set -eu
: "${JAVA_HOME:?set JAVA_HOME to the pinned JDK}"
: "${JOERN_CLI:?set JOERN_CLI to the pinned joern-cli directory}"
dest=${1:?usage: build-joern-include.sh NEW-TOOLS-DIRECTORY}
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
mkdir "$dest"
dest=$(cd "$dest" && pwd -P)
mkdir "$dest/src" "$dest/runtime" "$dest/classes"
sha=9a5f7a7cfa11ef454ea1403b869fc9b3ccd4b9f3
curl -fsSL "https://codeload.github.com/joernio/astgen-monorepo/tar.gz/$sha" -o "$dest/source.tar.gz"
tar -xzf "$dest/source.tar.gz" --strip-components=2 -C "$dest/src" "astgen-monorepo-$sha/javascript-astgen"
curl -fsSL 'https://registry.npmjs.org/@oven/bun-darwin-aarch64/-/bun-darwin-aarch64-1.4.5.tgz' -o "$dest/bun.tgz"
actual=$(openssl dgst -sha512 -binary "$dest/bun.tgz" | openssl base64 -A)
test "$actual" = '4MIFXHmctH2EhAxLXm2/qxNtv17dFtLJylvaOCsrgq6KSqHTs6eW5YSrJjRbJxYUJaR901fsN8JfZOa+CsWpWQ=='
tar -xzf "$dest/bun.tgz" -C "$dest/runtime"
cd "$dest/src"
patch -p1 < "$here/astgen-include.patch"
bun="$dest/runtime/package/bin/bun"
BUN_INSTALL_CACHE_DIR="$dest/cache" "$bun" install --frozen-lockfile --ignore-scripts
mkdir lib
cp node_modules/typescript/lib/lib.*.d.ts lib/
"$bun" build --compile --format=esm --bytecode --minify --asset ./lib \
    --no-compile-autoload-dotenv --no-compile-autoload-bunfig \
    --no-compile-autoload-tsconfig --no-compile-autoload-package-json \
    src/astgen.ts src/AstWorker.ts --outfile "$dest/astgen-listed"
cd "$dest"
curl -fsSL 'https://raw.githubusercontent.com/joernio/joern/v4.0.705/joern-cli/frontends/jssrc2cpg/src/main/scala/io/joern/jssrc2cpg/utils/AstGenRunner.scala' -o AstGenRunner.scala
curl -fsSL 'https://raw.githubusercontent.com/joernio/joern/v4.0.705/joern-cli/frontends/jssrc2cpg/src/main/scala/io/joern/jssrc2cpg/passes/ConfigPass.scala' -o ConfigPass.scala
patch -p1 < "$here/jssrc2cpg-include.patch"
"$JAVA_HOME/bin/java" -cp "$JOERN_CLI/frontends/jssrc2cpg/lib/*" dotty.tools.dotc.Main \
    -usejavacp -d classes AstGenRunner.scala ConfigPass.scala
