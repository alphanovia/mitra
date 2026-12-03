# Hidden check: semver

`acceptance.sh FOLDER` builds the cargo project in FOLDER (`cargo build
--release`, its target inside FOLDER) and runs `target/release/semver` as
a user would: 30 checks of arguments in, standard output and exit code
out, each run cut at 10 seconds.

- 10 bumps print the right version and exit 0: one more at the level, 0
  below it (`1.4.9` patch is `1.4.10`, `0.9.9` patch is `0.9.10`), the
  pre-release dropped (`1.2.3-beta` minor is `1.3.0`).
- 20 bad inputs print nothing on standard output and exit non-zero: the
  command's shape (no words, too few, too many, not `bump`), the level
  (`huge`, `Minor`), and the version (empty, two or four numbers, leading
  zeros, a sign, `v`, a space, `1..2`, an empty pre-release, `+build`).

Every check follows from the semver model as the cases state it: the
header of every variant says the tool is named `semver`, prints on
standard output and exits 0, and on bad input prints nothing on standard
output and exits non-zero. From the reference acceptance script, one
check was added (`0.9.9` patch, the model's own example); none dropped.

Last line `N passed, M failed`; exit 0 all pass, 1 some fail, 2 nothing
to run (no build or no binary: every check counted failed).

## Validated

- The reference, `examples/semver`: `30 passed, 0 failed`, exit 0.
- The reference with `examples/semver/benchmark/planted/bug.diff` (a
  minor bump keeps the patch): `28 passed, 2 failed`, exit 1 (`bump minor
  1.4.2` gives `1.5.2`; `bump minor 1.2.3-beta` gives `1.3.3`).
- An empty folder: `0 passed, 30 failed`, exit 2.
