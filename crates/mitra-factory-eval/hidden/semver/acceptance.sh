#!/usr/bin/env bash
# The hidden check of the semver cases: a semver tool graded as a user
# would, arguments in, standard output and exit code out. Every check
# follows from the semver model (examples/semver/semver.mitra and its
# variants under cases/semver-*).
#
#   acceptance.sh FOLDER     FOLDER: the cargo project the factory built
#
# Last line: `N passed, M failed`. Exit 0 when all pass, 1 when some
# fail, 2 when there is nothing to run (no build, no binary): then every
# check counts as failed.
set -u
dir="${1:?usage: acceptance.sh FOLDER}"
dir="$(cd "$dir" && pwd)" || { echo "no folder $1"; exit 2; }

bin="$dir/target/release/semver"
built=1
if ! (cd "$dir" && cargo build --release -q --target-dir "$dir/target") >/dev/null 2>&1; then
    echo "build failed"; built=0
elif [ ! -x "$bin" ]; then
    echo "no target/release/semver in $dir"; built=0
fi
if [ "$built" = 0 ]; then
    # A stand-in that answers every check wrongly: prints, exits 0.
    stub="$(mktemp)"; printf '#!/bin/sh\necho no-build\n' > "$stub"; chmod +x "$stub"; bin="$stub"
fi

# Each run of the tool gets 10 seconds.
run() { perl -e 'alarm 10; exec @ARGV or exit 127' "$bin" "$@"; }

pass=0; fail=0
ok() { # ok EXPECTED ARGS...: prints EXPECTED, exits 0
    local want="$1"; shift
    local got code; got="$(run "$@" 2>/dev/null)"; code=$?
    if [ "$code" = 0 ] && [ "$got" = "$want" ]; then pass=$((pass+1))
    else fail=$((fail+1)); printf 'FAIL  semver %s\n      want "%s", got "%s" (exit %s)\n' "$*" "$want" "$got" "$code"; fi
}
no() { # no ARGS...: prints nothing on standard output, exits not 0
    local got code; got="$(run "$@" 2>/dev/null)"; code=$?
    if [ "$code" != 0 ] && [ "$code" != 142 ] && [ -z "$got" ]; then pass=$((pass+1))
    else fail=$((fail+1)); printf 'FAIL  semver %s\n      want a failure, got "%s" (exit %s)\n' "$*" "$got" "$code"; fi
}

# Bumps: one more at the level, 0 below it.
ok 1.5.0     bump minor 1.4.2
ok 2.0.0     bump major 1.4.2
ok 1.4.3     bump patch 1.4.2
ok 1.4.10    bump patch 1.4.9
ok 0.9.10    bump patch 0.9.9
ok 1.0.0     bump major 0.0.0
ok 10.20.31  bump patch 10.20.30
# A pre-release is dropped.
ok 2.0.0     bump major 1.4.2-rc.1
ok 1.3.0     bump minor 1.2.3-beta
ok 1.2.4     bump patch 1.2.3-rc.1
# The command line: `bump`, a level in lower case, a version, nothing more.
no
no bump
no bump minor
no grow minor 1.4.2
no bump minor 1.4.2 extra
no bump huge 1.4.2
no bump Minor 1.4.2
# The version: three whole decimal numbers, no sign, no leading zero, an
# optional pre-release that is not empty, no build metadata.
no bump minor ""
no bump minor 1.4
no bump minor 1.4.2.0
no bump minor 01.4.2
no bump minor 1.04.2
no bump minor 1.x.2
no bump minor -1.4.2
no bump minor +1.4.2
no bump minor v1.4.2
no bump minor " 1.4.2"
no bump minor 1..2
no bump minor 1.4.2-
no bump minor 1.4.2+build

echo "$pass passed, $fail failed"
[ "$built" = 0 ] && exit 2
[ "$fail" = 0 ] && exit 0 || exit 1
