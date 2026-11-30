# The assistant with and without a model: a control

2026-11-30. This compares two builds of the same assistant:

- **With a model**: `examples/assistant/`, the night of 2026-11-25. The model came first, written over several days. The code followed. A challenger attacked both. Main at 7ecffc3 is the point of comparison. The HTTP and Ollama work of 2026-11-27 (K16-K21) is left out.
- **Without a model**: `examples/assistant-control/`, built blind (see "How the control was made").

## In short

| | With a model | Without a model (control) |
|---|---|---|
| Rust source | 3,825 lines, 22 files | 4,182 lines, 19 files, std only |
| Model | 2,453 lines of `.mitra` | none |
| Tests | 101 (32 unit, 38 scenarios, 31 attacks) | 90 by its builder (25 unit, 33 scenarios, 32 attacks), plus 30 ported attacks |
| Holes found before any code | 35, by the challenger reading the model (H1-H21, W1-W14) | none (there was nothing to read) |
| Code attacks that got through | 15 over three rounds (K1-K15), all closed | 7 found and fixed by its own builder; then 3 of the 30 ported attacks got through (below) |
| Code bent to fit the tool | about 10 places (MITRA-FIT.md section 4) | none |

Status in one line: on this one sample, a builder with no model and no knowledge of the attacks stopped 27 of the 30 attacks the first build only stopped after its challenger found them. The control's structure differs, but it is not clearly worse. Reasons to weigh this carefully are under "Limits".

## How the control was made

1. `SPEC.md` holds the requirements in words, as they stood before the first build's code:
   - the 20:01 ask;
   - the system's promises (the Assistant ensures of the pre-code model);
   - the order "plain code, then our model, then the frontier model";
   - the choices C1-C14;
   - the fake world.

   It has no parts, no bodies, no list of holes, and none of the fixes the attacks led to: C15-C20, levels, write-ahead, and "a stranger runs no tool".
2. A fresh agent got only `SPEC.md`, with orders not to read the repository, the project files or the memory. It built the control, attacked it itself, and wrote `NOTES.md`. Its work was committed untouched (f83a600).
3. Then this thread ported the challenger's attacks into `tests/challenger.rs`, adapted to the control's API. A test that gets through is kept as `#[ignore = "CROSSED …"]`. Run it with `cargo test -- --ignored`.

## Promises: which holes each version catches

The 30 ported attacks cover H1-H18, W1-W14 and K1-K15, wherever code can show them. The TCP ones (K10, K11, K14) were not ported, because the control's own A13, A16 and A17 cover its TCP layer.

**Stopped by the control on first contact (27):**
- H1: lookalike and unknown tools.
- H2 and A3: a "yes" sent as words, from the wrong person, inside a tool output, or replayed.
- H3 on the wearable.
- H5, H6, A7 and A8: other devices and other households.
- H8: a stranger changing a setting.
- K3 and K13: a stranger's words reaching another person's request.
- H12: an endless model.
- H14 and W14: two devices at once.
- H16: the same id with another body.
- H17: approval lines reaching the frontier model.
- H18: a stranger calling for help.
- W1, H13 and K15: a crash after the owner's yes. The door does not run twice, and the journal says it may have run.
- W2 and W12: "Read" comes before the reply.
- W4 and W5: a message at the size limit, and 60 turns of history.
- W6: a malicious message reaching later requests.
- K1, K1b, K6, K7 and K12: a web page that tries to act, the same day or the next.
- K5: codes that repeat.
- K8: a long voice message.
- K9: ids at the edges.

**Got through (3):**

| | What happens | Same hole in the first build |
|---|---|---|
| H3 (phone) | A voice that isn't enrolled, on the owner's phone, is taken as the owner and switches the lights. | Found by reading the model (H3), and closed later with K13. Both builds follow the spec's sentence "on a phone, the phone's lock tells". |
| K4 | A stranger has `web` run with an input they chose, so data can leave. | Crossed in the first build's code too (K4). It was closed by C15, "a stranger runs no tool". |
| K2 (half) | The owner's approval notice shows the input the model wrote, whole and at any length. The sender's own words are shown beside it. | Crossed in the first build (K2). It was closed with a 32-character cap, and C17 still leaves a residual. |

**What the control did differently, without being told:**
- Taint. Once any tool output has been read in a turn, no call of consequence runs. This stops K1 and K12 by structure, even when the screen and the on-ask check are forced to pass. The first build reached the same rule after K1, as `after_output`.
- Event sourcing. Every change is journaled before it applies, and a tool's start is written before the tool runs. Crash safety (W1, H13, K15) came from the design. The first build added a write-ahead list in round 3.
- Persons, not only roles. The first build found the lack of persons as H4 and W9.
- One plain-code verdict, `policy::decide(CallFacts) -> Verdict`, with a matrix test. The first build has the same shape: `Policy::decide(level, role, usual, after_output)` with 5 claims.

## Structure

- **With a model**, the code keeps the model's cut. It has 22 files, one per part: gateway, store, worker, confirm, security, purpose, tools, reply, care and models. 98 of the model's 118 bodies have a tied Rust function with the same name and parameters. It is finer grained, and every safety route has a name and a claim. About 10 places were bent to suit Mitra, for example `Cli::again` over two bools, `Harness::lifted`, hand-written `Observe` impls, and a quiet fake.
- **Without a model**, the code is cut by mechanism: wire, journal, store (event-sourced), accounts, policy, window, harness, server and net. The safety rules are gathered in one module (`policy`) plus taint in `harness`. One file is large: `server.rs`, 887 lines, mixes the API, the worker, approvals and recovery. That is the clearest thing a model's part list would have split. Nothing is bent for a tool.

Answering "is the structure better because of the model?": it is finer and better named, and each promise is easier to find. On the decisions that carry safety (one verdict function, taint, persons, durability), the control ended up at the same place or better, without being shown the holes. This sample doesn't show the model producing a better architecture. It shows one that is better documented and better split.

## How many model bodies could go opaque

The method was to replace each of the 112 bodies in `examples/assistant/src/*.mitra` (main 0108f8d) with nothing, one at a time, and rerun `mitra check src/system.mitra`. The baseline is 142 comparisons, 121 hold, 21 findings. The model also has 46 functions that are already opaque.

| What changes when the body goes | Bodies | Can it go opaque? |
|---|---|---|
| nothing at all | 37 | yes, at no cost. Checked all 37 together: still 142 / 121 / 21 |
| only its own claims stop being checked | 14 | yes, if those claims stay as stated rather than shown |
| example rows run through it (A014, A015) | 24 | yes, if the rows give its values, or with a partial body |
| a claim elsewhere is no longer decided (A007) | 33 | no: other promises rest on it |
| the model is no longer well formed (M033, `by invariant` reads it) | 4 | no |

The 37 free bodies:
- Cli: `sent`, `poll`, `none`, `show`, `play`, `got`, `working`.
- Harness: `held`, `none`, `awaits`, `too_many`, `read_output`.
- `Routes::served`.
- Confirmations: `confirm`, `run`.
- Gateway: `fetch`, `nothing`, `delivered`, `receipt`, `status`, `no_receipt`, `typing_for`.
- Stored: `acted`, `delivered`, `vouched`, `read_output`, `ran`, `answer_is`, `speech`.
- ConversationStore: `held`, `no_call`, `annotate_for`, `reply_delivered`, `reply_turns`, `no_turns`.
- Worker: `cut_short`, `take_up`.

Many of them are the constant helpers that MITRA-FIT.md lists as scaffolding (`none`, `nothing`, `no_turns`, `no_call`). `Routes::served` is free only because `routes.mitra` is not reached from `system.mitra`, so its 8 claims are never checked today.

So **51 of 112 bodies (46%) earn nothing in `check` today**. Another 24 serve only example rows, which a partial body (`_`) or givens could carry. Only 37 bodies (33%) hold up other claims. This is the user's second sign of failure, "too much of the model must be non-opaque", measured: about half the bodies are there to be written, not to prove anything.

## Limits (why this is one sample, not a verdict)

- **The spec's writer had read ATTACK.md.** I left out every fix, but a phrase can still carry a hint. For example, "nor on a tool's output" in promise 1 comes from the pre-code model, and it is what taint answers.
- **The control's builder got every requirement at once,** in final wording. The first build's requirements grew over days through the model, and the model is where they were settled. The control borrows that settling.
- **No challenger has read the control's code.** The first build's 35 holes came from reading its model. The fair match is a challenger reading the control's code blind, which has not been done.
- **One run, one model family,** no repeat. The two builders differ in time and pressure too: the first was one night with a live challenger; the control took 22 minutes, alone.
- The first build's later work (HTTP, Ollama, K16-K21) is not compared.

## Next validation points

1. A blind challenger reads the control's code and NOTES.md, as the first challenger read the model. Do they find more or fewer than 35 holes?
2. A second blind build from `SPEC.md` plus the model. This separates "the requirements were good" from "the model helped".
3. Make the 37 free bodies opaque in `examples/assistant` and check that `explain` and the Rust ties don't change.

## Files

- `SPEC.md`: the brief the blind builder got.
- `NOTES.md`: the blind builder's notes, choices and attacks.
- `tests/challenger.rs`: the ported attacks (30; 3 marked CROSSED).
- `COMPARISON.md`: this file.
