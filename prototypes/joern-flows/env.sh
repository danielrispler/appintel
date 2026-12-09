# Source this file. Paths are for the machine the experiment ran on; override as needed.
SCRATCH=${SCRATCH:-/private/tmp/claude-501/-Users-danielrispler-work-appintel/49a4c2c5-24ed-4093-85d5-4f44dd4cf0f8/scratchpad}
export JAVA_HOME=${JAVA_HOME:-/Users/danielrispler/work/appintel/prototypes/storage-bench/.tools/jdk/jdk-21.0.13.1+2/Contents/Home}
export JOERN_HOME=${JOERN_HOME:-$SCRATCH/tools/joern/joern-cli}
# The macOS launchers call greadlink (GNU coreutils). shim/greadlink forwards to /usr/bin/readlink,
# which supports -f on current macOS.
export PATH="$SCRATCH/tools/shim:$JAVA_HOME/bin:$JOERN_HOME:$PATH"
export SRC=${SRC:-$SCRATCH/src}
export CPG=${CPG:-$SCRATCH/cpg}
export OUT=${OUT:-$SCRATCH/out}
HEAP=${HEAP:-16g}
