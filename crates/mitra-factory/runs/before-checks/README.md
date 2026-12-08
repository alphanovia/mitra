# Runs from before the factory's checks

The self-build chain of 2026-12-05 (selfbuild-01 to 10) ran a factory
that had no static checks and no count of unmeasured examples: their
reports have no `tests.lint` and no `tally.unmeasured`. Their Done is not
today's Done, so the evaluation `Runs` (src/runs.mitra) does not read
them: it reads the folders directly under runs/ only. They are kept as
the record of those runs.
