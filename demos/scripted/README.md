# Scripted model demo

```sh
demos/scripted/run.sh
```

It lists the models on offer, read from the provider with `harness-api` (one call on Max's login, no model call), then starts a test brain named `scripted` with `node dev/drive.mjs up`, and prints its link, whose every role runs on the scripted model by default: no model call, no cost. Its first chat runs `mandate.md`, a script of three responses: a `bash` call, a `spawn` of a fork that streams its reply a word at a time, and a 60-line reply; the script prints the chat's transcript once it settles. Then Max sends a reply of only a thought (`think "…" say`) and writes again: the request after the thought must put its cache breakpoint on a block the API takes one on, since the scripted model refuses what the API refuses (`crates/provider/src/contract.rs`), so the chat answers rather than failing with #320's 400. `node dev/drive.mjs down --brain scripted` ends the brain and the limbs it started.

What to look for:
- The chat's tool call and its result, the fork's reply, then the long reply streaming in.
- The model pill lists the newest model of each family the provider returned, and `Scripted (no cost)`.
- Send the chat a script of your own. Each line starting with a verb is one response; other text is echoed back:
  - `say TEXT` (with no TEXT, nothing is said: `think "TEXT" say` is a thought alone)
  - `tool NAME JSON` (more `tool NAME JSON` on the same line are in the same response)
  - `long N`
  - `vary TEXT` (adds which time this request was asked, so a retry gives other words)
  - `error STATUS TEXT`
  - `limit SECONDS`
  - `fail TEXT`
  - `drop`
  
  A verb may follow `slow MS` (stream each piece after MS) or `flaky STATUS` (refused once, then answered; `flaky STATUSxN`, N times). For example `flaky 529 slow 300 say retried, then streamed slowly`, which you can stop mid-stream.

The verbs are documented in `crates/provider/src/scripted.rs`. Any brain can choose the model too: `model: scripted` in a role file, or the pill on one chat.
