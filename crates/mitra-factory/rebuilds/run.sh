#!/bin/sh
# Rebuild the factory from scratch with the factory, then keep the run in
# rebuilds/NAME for the evaluation `Rebuilds` (src/rebuilds.mitra).
#
#   sh crates/mitra-factory/rebuilds/run.sh NAME [MODEL_DIR]
#
# Run it from the repository's root, on a machine where `claude` is signed
# in. MODEL_DIR is the model to build (a folder with mitra.toml and
# src/factory.mitra); by default the model of rebuild-10's request,
# taken from its bundle, so the two runs can be compared.
# Cost: about 700k tokens and 25 to 60 minutes (budget below: 8 cycles,
# 2M tokens, 90 min of sessions).
set -eu

NAME=${1:?give the run a name, such as rebuild-11}
ROOT=$(pwd)
OUT="$ROOT/crates/mitra-factory/rebuilds/$NAME"
[ -f "$ROOT/crates/mitra-factory/src/rebuilds.mitra" ] || { echo "run it from the repository's root" >&2; exit 2; }
[ -e "$OUT" ] && { echo "$OUT exists already" >&2; exit 2; }
HARNESS=${HARNESS:-claude}

echo "== building mitra and the factory (release)"
cargo build --release -q -p mitra-cli -p mitra-factory

WORK=$(mktemp -d "${TMPDIR:-/tmp}/mitra-rebuild.XXXXXX")
echo "== working in $WORK"

# The tools the sessions call, copied so that their path names no repository.
mkdir -p "$WORK/bin"
cp "$ROOT/target/release/mitra" "$WORK/bin/mitra"

# The model to build.
if [ $# -ge 2 ]; then
    MODEL=$(cd "$2" && pwd)
else
    MODEL="$WORK/model"
    git init -q "$WORK/old"
    B="$ROOT/crates/mitra-factory/rebuilds/rebuild-10/rebuild.bundle"
    git -C "$WORK/old" fetch -q "$B" rebuild
    REQ=$(git -C "$WORK/old" log --format='%H %s' FETCH_HEAD | sed -n 's/ factory: the request$//p')
    mkdir -p "$MODEL"
    git -C "$WORK/old" archive "$REQ" | tar -x -C "$MODEL"
fi

# A fresh repository: a README and nothing else, no history of any factory.
SEED="$WORK/seed"
git init -q -b main "$SEED"
printf '# Factory\n\nBuilt by the factory from its model.\n' > "$SEED/README.md"
printf 'target/\n' > "$SEED/.gitignore"
git -C "$SEED" add -A
git -C "$SEED" -c user.name=seed -c user.email=seed@localhost commit -q -m seed

cat > "$WORK/factory.toml" <<TOML
repository = "$SEED"
folder = "$WORK/work"
model_root = ""
build_root = ""
mitra = "$WORK/bin/mitra"

[budget]
cycles = 8
tokens = 2000000
seconds = 5400
stall = 2

[intuition]
harness = "$HARNESS"
prompt = "You are the Intuition of a build team: you read the state and recognise what matters. You review only what you checked yourself, and say done only when nothing Mitra's asks guide calls blocking is left."

[search]
harness = "$HARNESS"
prompt = "You are the Search of a build team: you make progress on one focus at a time, with the smallest working change and its tests."

[compress]
harness = "$HARNESS"
prompt = "You are the Compress of a build team: you make the code and the model simpler without losing what they promise."
TOML
[ -n "${PROGRAM:-}" ] && sed -i.bak "s|^harness = \"command\"|harness = \"command\"\nprogram = \"$PROGRAM\"|" "$WORK/factory.toml"

echo "== running the factory (this takes a while)"
set +e
(cd "$WORK" && "$ROOT/target/release/mitra-factory" --settings factory.toml --model "$MODEL" \
    --entry src/factory.mitra --at main --output rebuild \
    --ask "Build this factory from its model, in Rust, with its tests." \
    --report "$WORK/report.json") | tee "$WORK/out.txt"
set -e

mkdir -p "$OUT"
cp "$WORK/report.json" "$WORK/out.txt" "$OUT/"
if git -C "$SEED" rev-parse -q --verify rebuild >/dev/null; then
    git -C "$SEED" bundle create -q "$OUT/rebuild.bundle" rebuild
    echo "== kept in $OUT: rebuild.bundle, report.json, out.txt"
else
    echo "== no branch was made: report kept in $OUT, no bundle (Rebuilds reads only folders with a bundle)"
fi
echo "next: cargo test --release -p mitra-factory --test rebuilds -- --nocapture"
