# The factory rebuilt from its own model

Each folder is one run of the factory on its own model alone, in a fresh
repository: `rebuild.bundle` (the output branch, from the seed commit to
the tip) and the `report.json` the run wrote. The evaluation `Rebuilds`
(src/rebuilds.mitra) reads them: tests/rebuilds.rs replays each bundle,
then builds, checks and explains the rebuilt tip again with today's
cargo and mitra.

- rebuild-10: 2026-12-06, the factory of 27a370d, Claude Code in the
  three roles, Done in 4 cycles, 673k tokens, 25 min.

A new run costs a real model (hundreds of thousands of tokens) and a
signed-in harness: run the factory on src/ in a fresh repository where
Claude Code is signed in, then add the output here.
