# The factory rebuilt from its own model

Each folder is one run of the factory on its own model alone, in a fresh
repository: `rebuild.bundle` (the output branch, from the seed commit to
the tip) and the `report.json` the run wrote. The evaluation `Rebuilds`
(src/rebuilds.mitra) reads them: tests/rebuilds.rs replays each bundle,
then builds, checks and explains the rebuilt tip again with today's
cargo and mitra.

- rebuild-10: 2026-12-06, the factory of 27a370d, Claude Code in the
  three roles, Done in 4 cycles, 673k tokens, 25 min.

A new run costs a real model (about 700k tokens) and a signed-in Claude
Code: from the repository's root, `sh crates/mitra-factory/rebuilds/run.sh
rebuild-11` builds rebuild-10's model again in a fresh repository and
keeps the run here.
