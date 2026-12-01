# The Mitra language reference

Read it in order: each chapter starts from what the one before taught.
Every example is taken from a file in [examples/](../../examples), and
a test checks that those files pass `mitra check`.

1. [The ideas](1-ideas.md): model, system, evidence; the three
   questions; verdicts and trust numbers.
2. [Parts](2-parts.md): subjects and environments, requires and
   ensures, claims of a part, parts inside parts, a part as a type,
   reopening a part.
3. [Functions and claims](3-functions.md): opaque functions and bodies,
   claims, examples, claims about calls, type parameters, functions as
   values, partial bodies, `all`, ranges.
4. [Values](4-values.md): numbers, records, enums and `match`,
   sequences, text, loops, trees, blocks, `let` and `if`.
5. [Ties and evidence](5-ties-and-evidence.md): tying the model to code,
   from the code or the store, tests that measure, reviews and measurements by hand.
6. [Rules and proofs](6-rules-and-proofs.md): `p, q |- c`, proofs,
   propositions over many points.
7. [Contracts and use](7-contracts-and-use.md): what several functions
   promise alike, associated types and bounds, a contract that extends
   another, reading names from another part, the standard model.
8. [The commands](8-commands.md): `check`, `explain`, `blame`, `mc`,
   `search`, `trace`, `ties`, `mitra.toml`, exit codes.
9. [Codes](codes/README.md): every error and finding, with an example
   and the fix.
