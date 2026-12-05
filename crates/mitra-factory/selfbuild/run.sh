#!/bin/sh
# The self-build: the factory builds Mitra (language crates + CLI) from
# Mitra's model of itself alone, in a fresh repository with no code.
#   sh crates/mitra-factory/selfbuild/run.sh [WORK]   (from the repo root)
# WORK (default /tmp/mitra-selfbuild) must not exist yet. Output: WORK/run.log,
# WORK/report.json, and branch factory/selfbuild in WORK/seed.
set -eu
REPO=$(pwd)
HERE=$REPO/crates/mitra-factory/selfbuild
W=${1:-/tmp/mitra-selfbuild}
[ -e "$W" ] && { echo "$W exists: give another or remove it"; exit 2; }
cargo build --release -p mitra-cli -p mitra-factory
mkdir -p "$W/bin" "$W/model" "$W/seed"
cp target/release/mitra target/release/mitra-factory "$W/bin/"
# The model: every .mitra of the language crates, the reader and the test
# macros, std/ and mitra.toml. Not the store (evidence.mitra): its reviews
# and ties are about the real code.
cp -R std mitra.toml "$W/model/"
find crates/mitra-lang crates/mitra-store crates/mitra-cli rust -name '*.mitra' | while read f; do
  mkdir -p "$W/model/$(dirname "$f")"; cp "$f" "$W/model/$f"; done
(cd "$W/model" && "$W/bin/mitra" check crates/mitra-cli/src/main.mitra | tail -1)
cd "$W/seed"
git init -q -b main
printf 'target/\n' > .gitignore
printf '# Mitra, built from its model\n\nThe model (every .mitra file, mitra.toml and std/) is the only input.\n' > README.md
git add -A && git -c user.name=seed -c user.email=seed@localhost commit -qm "Empty repository: the self-build starts here"
sed -e "s#@SEED@#$W/seed#" -e "s#@WORK@#$W/work#" -e "s#@MITRA@#$W/bin/mitra#" "$HERE/factory.toml" > "$W/factory.toml"
cd "$W"
bin/mitra-factory --settings factory.toml --model model --entry crates/mitra-cli/src/main.mitra \
  --at main --output factory/selfbuild --ask-file "$HERE/ask.md" --report report.json 2>&1 | tee run.log
