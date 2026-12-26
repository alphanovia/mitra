# 1. The ideas

## Model, system, evidence

- The **system** is what you build: code, and the world it runs in.
- The **model** is what you say the system does, written in Mitra. It
  is code too: it has functions, values and types, and Mitra can run
  it.
- The **evidence** is what was seen of the system: tests that passed or
  failed, measurements, reviews by people or agents, proofs.

Mitra never assumes the model is right, nor the code, nor the tests. It
weighs what each says against the others.

## The three questions

| Command | Question | Reads |
|---|---|---|
| `mitra check` | Is the model coherent on its own? | the model |
| `mitra explain` | Does the model explain what the evidence saw? | model, code, the tests it runs, store |
| `mitra blame` | If not, which piece is most likely wrong? | the same |

`check` needs no code at all: you can settle a spec before writing a
line of it.

## Claims, and what holds them

The model is made of statements: a function's **claims** (`q * b <= a`),
a part's **requires** (what it needs) and **ensures** (what it
promises), **rules** (`p, q |- c`: if p and q then c), and **ties**
(this Rust function is that model function).

Each statement is held by something:

| Held by | Example | Strength |
|---|---|---|
| only the model | a claim nobody tested | none: it is a hypothesis |
| a test run | `div(6, 2) == 3` passed | one run's worth |
| many runs | 100 runs at that point | more |
| a review | "I read `spec`, it holds" | one voice's worth |
| a proof the checker took | `by ponens(…)` | one checker's worth |

A piece of evidence is a voice and what it says: a review and who wrote
it, a measurement and the test that took it, a proof and the checker, at
its version, that ran. None is special, and a proof is never required.
Most claims live on tests and reviews.

## Verdicts

`mitra explain` gives each statement one verdict:

A piece is of one of two families, by what it speaks of.

**Ours**: our claims, promises, links and code, which we owe evidence for.

- **unsupported**: no evidence, or evidence that needs something only we
  say: a claim no one tested, or a link no one reviewed (that an ensure's
  `from` list gives it). The line says `1 link to review` when a review
  is all it waits for;
- **explained**: some evidence holds it, and all that evidence needs is
  evidence too, or of the world. Explained means given what it rests on:
  the line says ``given `Clock::now::forward` `` when that is a claim of
  the world;
- **contradicted**: evidence goes against it.

**The world's**: what we can't change, only look at again. A claim on
what a function of an `environment` with no body gives, and a require
said in words. It starts as

- **assumed**, and stays so however many tests agree: they raise its
  number, not its verdict. Or it is
- **contradicted**.

At its end, explain lists the pieces of the world the promises stand on,
the least shown first: that is where a run against the real thing counts
most.

A promise stands only as far as the pieces it rests on, whatever review
says it holds: the review is one piece more, and can be wrong like any
other. When a piece is contradicted, so is the promise, and every promise
on it; when a piece is unsupported, so is the promise. From several lists
(`from (a) | (b)`), one that stands is enough. The line names the piece:
``it rests on `reader::listed`, unsupported``.

A require that names another part's ensure (`require checked:
check::sound;`) is that ensure by another name: Mitra checks the link
itself, so it is never an assumption.

## Trust numbers

A verdict is the best answer the evidence gives. The number beside it says
how sure that verdict is, so how easily more evidence could break it:

```text
explained fragile correct(calc::div, (6, 2)) 0.67 (b 0.33, d 0.00, u 0.67: 1 for, 0 against, test:tests::div_by_two)
```

- `b` (belief), `d` (disbelief) and `u` (uncertainty) add up to 1. They
  come from weighing the evidence for and against: with `r` for, `s`
  against, `b = r / (r + s + 2)`, `d = s / (r + s + 2)`,
  `u = 2 / (r + s + 2)`.
- `0.67` is the **confidence**, `b + 0.5 × u`: 0.5 when nothing is known,
  and nearer 1 as evidence piles up. Beside `contradicted` it is how sure
  the contradiction is, not the piece.
- `fragile`, `firm` or `strong` is a word for that number
  ([chapter 5](5-ties-and-evidence.md#strength-fragile-firm-strong)).
- Then the counts, and the **voices** that gave them: `test:…` for a
  test, `human:…`, `agent:…`, `machine:…` for the others.

Evidence weighs by its kind:

| Evidence | Weight | Alone, it gives |
|---|---|---|
| the tests that saw a claim kept, however many | 1 | 0.67 |
| one voice's review | 1 | 0.67 |
| the evals run on the system, however many | 2 | 0.75 |
| a checker's proof | 10 | 0.92 |
| Mitra's compiler, that code it wrote does what the model's body does | 10 | 0.92 |

A test and a review give 0.75; the evals with them, 0.86. Many tests of one
claim count once: another test covers more cases, and proves no better. The
weights, the base rate (0.5), the prior weight (2) and the weight of a
voice are settings of `mitra.toml`
([chapter 8](8-commands.md#mitratoml)). This is Subjective Logic (Jøsang, 2016) on weights.

**Through the model.** A piece that rests on others is held by
**routes**, each a full set of pieces that, all good, give it. Its belief
is the chance that at least one route is good, a piece two routes need
counted once. Say `counts` has one reviewed link (0.33 of belief), and
two ways below it, a claim seen by a test (0.33) and evals of its own
(0.50):

    either way below    1 − 0.67 × 0.50 = 0.67
    and the link        0.67 × 0.33     = 0.22, so 0.61

So a piece can be surer than one it rests on, when another route does
without it; and it is never surer than what every route needs, here the
link: a second reader raises it, a tenth test hardly does. What makes
evidence independent is that it shares no piece. What one test saw run is
one piece, whichever claims it holds. A test on a stub needs
what the stub plays of the world to be right, a live one does not; two
reviews by one agent, in two sessions, are one voice.

## Findings are not errors

`mitra check` stops on an **error** (`error[M005]`): the model is not
well formed. A **finding** (`finding[A007]`) is something it saw and
reports, never silently drops: a claim it could not decide, a test it
could not use. An **ask** (`ask[X012]`) is a statement only a person
can settle, such as a link between an ensure and what it rests on:
`explain` lists each one and the review line to write. The exit code
stays 0. Every code has a page in
[codes/](codes/README.md).
