# Factory (draft 3)

A software factory fed by a Mitra model: a coding harness (opencode, or a
fake so tests need no inference) writes the code and its tests, reviews
it in turns of its own, and Mitra and the tests judge it.

In: a model, a git revision, an output branch, and whether to build from
scratch or from the diff. Out: a branch of commits from that revision,
with a report to judge it on.

Model only for now: start at `src/factory.mitra`. Choices still open are
marked CHOICE TO CONFIRM (Fn).

    mitra check examples/factory/src/factory.mitra
