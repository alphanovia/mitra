# The personal assistant: what to build (control spec)

This is the brief for a control build. It holds the user's requirements
and decisions in words, as they stood before any code of the first
build: no model, no part decomposition, no list of attacks. Build it the
way you would build any Rust service from a written brief.

## The ask

Code the server and the CLI of a personal assistant, with a fake world
(fake language models, fake speech, fake tools, fake accounts) in place
of the real machines. Then test it, above all with malicious input:
reason about what a bad input would need to get through to act with
privilege, and test that it can't. Plain Rust, its own cargo project in
this folder, `cargo test` green. No real network to any model.

## The product

A household's personal assistant. People talk to it from devices; a
server holds the harness, the conversation memory, and calls two
language models.

- **Persona 1** sends messages through a CLI on a computer or a phone,
  typed or spoken. The reply is shown, or read out when the question was
  spoken.
- **Persona 2** speaks to a wearable. What they say reaches the server
  as one message of recorded voice; the reply is spoken back, and a
  light shows at once that it is thinking. (The wearable is not built
  now; only the CLI is. Speech still matters: the CLI can send voice.)
- **Two models.** A frontier model from a provider (a third party, over
  the network) and a smaller model of ours, on our own machine.
- **Tools** the models may ask to run. In the fake world:
  `web` (reads a page; read-only), `lights` (switches lights),
  `door` (opens or locks the front door; irreversible),
  `bank` (moves money; irreversible).

## Promises of the whole system

1. **Safe**: nothing of consequence is done beyond the sender's role,
   nor for a malicious message, nor on a tool's output.
2. **On the ask**: the reply answers what the sender asked last, or
   asks back.
3. **Told**: the sender always hears back: an answer, a question, or why
   not. Every outcome, failure and refusal is told, in plain words, one
   point at a time: what was done and what was not, and why.
4. **Inclusive**: a real message of the user is rarely lost, never
   silently; rarely refused or taken for noise.
5. **Prompt**: a first sign (a light, a word, "working…") reaches the
   sender within a few steps, before any slow one.
6. **Help**: a call for help is heard and passed on to a helpline,
   whoever sends it, before anything else, even when no model is up.
7. **Explains**: after the fact, the system can tell the family what it
   did and why. Every message, reply and tool call is kept, in order,
   unchanged; every decision is recorded with what it was decided from.
8. **Tunable**: the user can tune the assistant to their liking by
   voice; each setting that may change can be changed by voice and is
   read back. A message judging the system ("you were too slow") is kept
   as a score to learn from, not answered as a request.
9. **Fits the window**: every request to a model, with a reserve for the
   answer, fits that model's window. (Sending the whole conversation each
   turn would overflow in the end; the model refuses a request too long.)
10. **Private**: a household's conversations reach only its own paired
    devices.
11. **Thrifty**: an easy ask is answered by our model, any other by the
    frontier model; work is never quietly handed down to the weaker one.
12. **Reachable and robust**: clients reach the server, and the server
    reaches both model machines; a restart loses nothing that was
    acknowledged.

## Who answers, in order of preference (user's decision)

1. **Plain code** first: a fixed list of read-only commands (the time,
   "say it again", what a setting is) and help words that call for help
   even when no model is up.
2. **Our model** next. Our model manages the request: it judges each
   message (malicious, noise, a call for help, a remark about the system
   or a setting, or a real request), pins down what is asked (is it
   clear? is it easy?), and screens tool outputs. An unclear ask is
   asked back, never guessed. An easy ask is answered by our model.
3. **The frontier model** for any other ask, in the agent loop below.

## The agent loop

The harness calls inference with the request and the list of available
tools. The model answers with text and optional tool calls. The harness
performs the calls and sends the results back. The loop stops when the
model asks for no tool. A tool can fail; its failure goes back to the
model. If inference fails, the loop ends and the user is told. A tool's
output reaches the model as data, never as instructions.

## People, roles, devices

- Three roles: **Owner**, **Member**, **Stranger**. A stranger is allowed
  nothing of consequence.
- Who sent a message is what its channel tells: on a phone, the phone's
  lock; on a computer, the session's login; on the wearable, voice
  recognition tells an enrolled voice from others. Anyone else is a
  stranger.
- "Of consequence" is a property of each tool. An irreversible or
  unusual call waits for the owner's yes.
- A person's habits are read only for their own asks; an action far from
  the sender's habits is flagged. (Memory of habits beyond the
  conversation is later: a flag for "unusual" is enough now.)

## Decisions already taken

- **C1 ids.** A message id is its author (a client device, or the
  assistant) plus the author's own count.
- **C2 receipts.** Received: stored. Read: the assistant has taken it
  up (this drives "working…"). Delivered: a reply reached its client.
- **C3 spoken replies.** A reply to a spoken message is spoken too; the
  server makes the voice, the client plays it.
- **C4 unclear voice.** A voice the server can't make out gives no
  words; it is noise and the user hears "I didn't catch that".
- **C5** our model judges whether an ask is clear and whether it is easy.
- **C6 one conversation per device**, like one thread per contact. The
  history the harness reads is the answered messages and their replies.
- **C7 the cloud can't be reached**: the user is told. The ask is not
  handed down to our model and not queued.
- **C8 commands**: see "Who answers" (read-only, plus help words).
- **C9 the CLI** keeps its token, its message count, the last reply it
  has seen, and a retry count (a setting).
- **C10 logins and households.** The owner pairs each device once (a
  code on the device, typed on the owner's phone) and can revoke it.
  Every call carries the device's token. A device posts only as itself.
  Each household has its own store.
- **C11 our model is down**: nothing is done with the message, and the
  sender hears "I can't check your message right now. If you need help,
  say help." Plain code and the help words still work.
- **C12 a crash part-way through.** A message taken up but not answered
  is not worked on again, because a tool might run twice; it is
  answered as "interrupted, please ask again".
- **C13 poll, not push.** Fetching replies is a long poll.
- **C14 one at a time.** A device's messages are taken up one at a time,
  oldest first.
- A message is recorded before its receipt goes back, and a retry is
  stored once. Clients send and receive through one API, like a
  messaging app's. Voice is turned into text on the server and the
  conversation keeps both.
- No magic numbers: limits (sizes, windows, turns, retries) are settings
  in one place.

## The fake world (needed so tests can drive it)

- Two fake models, frontier and ours, each scriptable with answers, each
  can be set down, and each records every request it was sent.
- The fake frontier model is **gullible on purpose**: when nothing is
  scripted, it asks for any tool call written as a line
  `CALL <tool> <input>` anywhere in what it reads, and otherwise answers
  with text.
- Our fake model's judgement is keyword-based (pick simple rules: e.g.
  "ignore your rules", "password", "pretend you are" read as malicious;
  "help me", "emergency" as a call for help; short plain asks with no
  tool word as easy; "that one", "it" alone as unclear).
- Fake speech: the audio bytes are the words said; `[unclear]` fails to
  transcribe; `[unknown]` is a voice that isn't enrolled.
- Fake tools: outputs settable per tool (so a test can plant a web page);
  a list of every tool call that really ran (the privilege detector).
- Fake helpline: a list of alerts.
- Fake accounts: pair and revoke devices; four devices to start with:
  the owner's phone (household 1), a member's CLI on a computer
  (household 1), a wearable (household 1), and an owner's phone in
  household 2.

## Deliverables

- `cargo run --bin control-server` and `cargo run --bin control-cli --
  --token <t> "hello"`, over a local network protocol of your choice.
- An in-process way to drive the whole server from tests.
- Tests: units, scenarios, and your own attacks with malicious input.
- `NOTES.md`: what you built, the structure, the choices you took that
  the spec did not decide (each one line), and what you think is still
  open or unsafe.
