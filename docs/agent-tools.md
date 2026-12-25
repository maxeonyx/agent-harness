# The tools an agent holds

The set agreed with Max on 22 Dec 2026. Vision S4 says what a role is; this says what its tools are and why.

## What Max wants

- **One idea is one tool.** "We've got read, edit, write tools for files, and read, edit, write tools for pages. Seems kind of dumb to me."
- **Code mode is one tool that calls the others:** "a JavaScript sandbox with access to tools to be called as JavaScript as opposed to as tools". "There should be a set of tools, right? There should also be code mode. Code mode is just one tool, but it lets you call any tools within the JavaScript sandbox."
- **Programs without a shell.** "The fact that agents write small programs in Bash is just kind of frustrating to me because I don't always want to give agents Bash. And as you say, Bash can't call tools."
- **Running in the background is not a tool:** "An option on the call itself for most, but not all tools, I guess", and not on `wait`. "Wait can take a time. Sounds great."
- **Starting an agent and opening a chat being different** "is a bit weird to me". But a flag on `spawn` that any agent could set "is not capability-based security" ([vision](vision.md)), and an "agent shan't manufacture an obligation for me without consent" (3 Aug 2026).
- **Broad tools go only where they're needed:** "An orchestrator agent doesn't need Bash. It has access to other agents that then have Bash" (12 Nov 2026).
- **`wait` gives what the call would have:** "I don't see why wait on any tool call shouldn't work the same as that tool call" (8 Dec 2026).
- **Old tools don't linger:** "We don't want to keep around old tool code versions forever, this might mean we have to force rebuild" (12 Aug 2026).
- **No `edit`:** "edit is kind of pointless. We only need write for the JS case. And as we see, if you have bash, you don't need anything else except for meta tools like spawn or wait" (23 Dec 2026).
- **`present` stays:** "There's a page that's shown to me, and there's an in-progress page."
- **A report cites a call** rather than calling a tool: "I don't get why there's a tool called attach."

## The set

| Tool | What it does |
|---|---|
| `read` | Opens anything with a name (below) |
| `write` | A file, or the agent's page, whole; or its own settings |
| `find` | Searches what was said |
| `bash` | Runs a command |
| `run` | Runs a JavaScript program that calls the agent's other tools |
| `spawn` | Starts one agent, `as` a `fork`, a `resume` or a role; `for_max` makes it Max's own chat, for an agent that talks with him |
| `wait` | For running work, for words, or for a time |
| `message` | Tells an agent something now, or Max, for the agent he talks with |
| `stop`, `pass` | As they are |
| `web_search` | Has a small model search the web, which gives its account and every link |
| `present`, `done`, `abandon` | As they are, for an agent that talks with Max |

The compact tools belong to the compaction design. A role still gets tool sets, and files and the shell are separate sets, so a role can work on files, and run programs, without a shell.

**Names `read` opens.** `path` is a file or directory, or: `page:staged` and `page:shown` (the agent's own page, and what Max was last shown of it), `max:…` (Max's words), `call:…` (an earlier call's whole output), `settings:` (the agent's own settings), `chat:NAME` or a task id, `skill:NAME`, an `https://` address (our own fetch). A file with such a name is `./NAME`, and each has a mark no plausible file has, a word and a colon: bare `page` was one, and clashed with directories called that. Chats, documents and commits also have a label with a dash (`call-3fa2c1`), or a name with `harness:` in front: `canonical` in `crates/core/src/id.rs` takes every form, wherever one is taken, and nothing prints those two. Each kind comes from a tool set, so an agent can open only the kinds its role gives it, and the description names only those. A chat is shown from its end back through its compactions, a page at a time, with a line for each call: its tool, its label, how it ended if it didn't complete, and its summary. Whoever can read a chat can open the calls in it by their labels.

**Changing part of something** is a program's: it reads, replaces and writes back, or an agent with a shell scripts it there. `write` says how many lines it changed, or that it changed none, and an agent sees that whatever its program returns, since a JavaScript `replace` that finds nothing says nothing.

**A PDF**, a file or on the web, opens as its pages, which `offset` and `limit` count: each as its text and then a picture, since the text has the figures exactly and the picture has the layout, the drawings and what was scanned. That is about 3,000 tokens a page (4,000 for a dense one, December 2026), so one `read` shows 10. A program gets every page's text and no picture. `crates/pdf` does it for both readers, in a confined process (`crates/confined`), rather than sending the provider's own `document` block: a page the provider refuses would be refused again on every later request of that context.

**`background`** is an option on `bash` and `run`, which it names, and on `spawn`, whose work goes by its agent's name. `wait` returns what the call itself would have.

**A time limit ends the waiting, not the command,** when an agent waits on it: `bash` answers with what was printed so far and the command runs on in the background, for the agent to `wait` for or `stop`. The calls written after it that would have waited for it move there too. Where nobody is there to decide, the limit stops the command: in a program, whose call throws, and in the background, where the agent gave the limit on purpose. `crates/program/src/limit.rs` has how.

**One `spawn` starts one agent,** under one name, which `wait`, `stop`, `pass`, `message` and `read chat:` all take. "I expect each spawn to just be a tool call" (31 Oct 2026). To start several, an agent makes several calls in one response, or loops in a program: when one call listed several, their owner heard none of them until the slowest had finished, a median of 2.5 minutes later in the background and 148 at worst (8 to 25 Dec 2026). A call settles as its agent ended: completed, failed, or interrupted with its report.

**`for_max` in `spawn`** makes the agent a chat of Max's, always in the background. It is in the definition only for an agent that already talks with him: for any other it doesn't exist. A fork of a chat holds the chat's definition, and is refused.

**A change to `spawn`'s definition** is tried on each model agents use before it lands, against the one before it: can it start three agents at once, resume the one that did the work for a follow-up, and start a fresh one for unrelated work in the same role? Resuming by accident is what to look for, and if a model does it, `resume` becomes its own tool. With one agent to a call, Opus 5.6 and Sonnet 5.6 did each of the three right in all 112 runs, as with the lists before it in 112 (25 Dec 2026). The agents' reports in such a trial have to be believable: given ones that contradicted what it could see, a model started a fresh agent rather than resume the one that wrote them.

**`message` to `max`** gives him an answer while the work goes on. He asked "Can you not do sudo?", the agent knew 15 seconds later, and he read it on the page after 8 minutes: in slow turns, half of what he asked was known three minutes before he had it (December 2026). Told in words to answer first, an agent still held it for the page, in all 27 replays of such moments; with somewhere to send it, it told him in 15 of 18, and said nothing where it had nothing to tell. His page draws it below the page he was shown, until a newer one takes its place, and in the history where it was said. It is an ordinary `message` call, with no record of its own. A fork leaves telling him to its source.

**`settings:`** is the agent's own settings as one JSON object: `name`, `effort`, `model`, `role`, and `set_by_max`, which lists those Max set. `settings:effort` is one of them, and a group in it would be reached with a dot. It is a name that `read` and `write` open, not a tool ("perhaps it makes sense to read and write settings rather than a special tool", and "consider a URL scheme which accepts JSON paths. So you can set the whole settings group. or just one individual setting?", 24 Dec 2026). A write changes what it names and leaves the rest, as a JSON merge patch does, so none needs a read first; if one change in it is refused, none is made. An agent sets its effort, and the name of its chat with Max. The name is the agent's to give because it is the one that knows what the work is, and it names the chat beside its first calls, with no request of its own ("rather than doing a separate title agent or whatever OpenCode does, I think just have the agent name itself", 23 Dec 2026). A fork is told of the name with its context and may not set one, since its name is what its starter knows it by. The effort is any agent's to set, so that a mechanical stretch runs at `low` and a hard decision at `xhigh` in one context: it could already start a fork of itself at any level, and changing its own costs no cache. The answer says the level it had, so it can go back to it. A name Max typed or an effort he picked is his: the agent changes it only when he asks, naming his words as `done` does, and only the refusal mentions that. Both are his for that chat: a resume carries them on, unless it is started at another level, and a fork does not. Whatever a chat was called before still finds it.

**`web_search` is the harness's own,** one request to a small model that holds the provider's search (`crates/provider/src/search.rs`). The provider writes its own tool's text, with today's date in UTC, ahead of everything else in a request that holds it. So when every agent held it, each lost its whole cache at midnight UTC, 13:00 in New Zealand: 49 of 54 steps across that hour, and none of 540 across any other (December 2026).

**Citing a call:** a report cites `[call:…]`, in brackets, and that call's real output goes to whoever reads the report. Without the brackets a label only names the call: a fresh agent's passing mentions brought 16 KiB nobody wanted. To bring an earlier call's output across a compaction, an agent `read`s `call:…` beside the compaction, like anything else it wants to open with.

**Bash output is cut by size alone:** up to 32 KiB is shown whole. With the limit at 16 KiB, agents went back for what was cut so often that showing it is cheaper; with it at 64 KiB, results over 32 KiB cost two to three times what they saved, being read again at every later request (45 of them, 23 Dec 2026).

## `run`

- One definition per tool gives both the direct tool and the function: same name, same arguments. The direct tool returns text for a model, the function a typed value, and the description says what each function returns.
- A program reaches exactly the tools its agent holds, routed by the same binding. The sandbox has no network and no files of its own, and nothing filters what a program may say: what it can reach is the limit. Every role gets `run`. Each call in it is an ordinary recorded call whose caller is the program.
- What the program returns or prints is its result, under the usual limit. In the chat it is one closed line that opens to its calls, reads included.
- A call that fails throws, a `bash` command with a non-zero exit included, with its output and exit code on the error. Uncaught, it ends the program, its other calls are stopped, and the result says what ran and keeps what was printed. Calls run side by side with `Promise.all`, and a program ends when all its calls have.
- After a restart the program runs again from the start, fed the recorded results of the calls it had made, in the order they settled. So the sandbox has no clock, no randomness and nothing that shows garbage collection; `Date` takes arguments only, in UTC, and the limit on a program that loops counts instructions, not seconds. A replay that asks for something else, or for fewer calls than the record holds, ends the program and says what ran. This lets a program wait for days, which is how an agent is woken later: `run({ background: "check", program: "await wait({ until: … })" })`.
- `keep` and `kept` give programs values that last from one to the next ("persistent variables across tool calls", 23 Dec 2026), with no file and without their agent seeing them. One `keep` sets all that is kept: "if you drop something from keep, it implicitly makes it not available in the future". A program's result says what is kept after its last `keep`, and names what it dropped or changed, since an agent can forget something and the later of two programs' `keep`s wins. What is kept goes with the context: a chat moved back has what was kept there, a fork starts with what its source had, and a compaction with nothing but what a `run` beside it keeps again. A kept function sees the others kept with it by name. A value is saved as the JavaScript that makes it, and what would not come back the same is refused where it was kept. One `keep` holds 4 MiB, some 1M tokens of text, and 8 MiB with `{ more: true }`, which only the refusal mentions: what is saved must load in a later program's 64 MiB heap. The brain never deletes a value, so each different one stays stored; the same one is stored once. `crates/program/src/kept.rs` and `crates/script/src/keep.js` have how.
- Not callable from a program: what ends a turn (`present`, `done`, `abandon`, the compact tools).
- A `run` waits for the calls written before it in the same response, and later ones wait for it. `present` waits for the calls before it too: one rule, in the core.
- A program's `wait` ends only on what it names, never on Max's words. `spawn` returns `{ok, result}`: `ok` is false if its agent failed or was stopped, and `result` says which. It throws only when no agent started.
- A running program can't be handed over with `pass`. One program makes at most 1,000 calls in any hour, so one that loops without end is stopped and one that waits between its looks goes on for days.

What a program is, in the code: `Caller::Program` in the core, `crates/script` for the sandbox, `crates/brain/src/programs.rs` for the thread each open run has, `crates/program/src/run.rs` for what agents read. A tool whose definition says what it `returns` is a function in it. In a program `bash` runs with `pipefail`: real models piped a check into `tail` and reported no failures, warned or not.

## The browser

What Max agreed: the browser is functions inside `run`, not a second sandbox with rules of its own ("Reasonable, yes. Definitely").

**Its actions are ordinary tools.** Each has one definition, so an agent can call it directly or as a function in a program, with the same name and the same one object of arguments as every other tool. There is one sandbox.

| Tool | What it does |
|---|---|
| `tab` | Opens a tab under a `background` name, and it is open for as long as that runs. A `run` written after it in the same response finds it open, so opening one costs no extra round |
| `tabs` | The tabs the agent can use |
| `look` | A tab's page as text, with a ref on each control |
| `goto`, `click`, `fill`, `type`, `press` | Act, and say what happened. `accept` answers what the page asks; unanswered, the call fails |
| `wait_for` | Until a selector matches or a script says so |
| `evaluate` | JavaScript in the tab's page, for a table as rows |
| `screenshot` | A picture |
| `front` | Shows Max the tab |

**Each action waits for the page to settle and says what it did:** what it landed on and what that is in, what the page sent its own site, a dialog and how it was answered, what text went and came. So cause sits beside effect, and little waiting is written by hand.

**What a program can't keep from its agent.** An action's words, and any picture a call showed, come after the program's result whether or not it returned them, each with its call's label. Without that, a program that clicked the wrong row would say it had finished. This is one rule for every tool: a tool says in its definition that its words are always shown, and a picture always is, `read`'s included. The words are cut to a few KiB, failures and what was sent to the site kept first, and the whole is opened as any cut result is.

**What it cost:** the same chore on Sonnet at medium effort (seven look-alike rows saved, two deleted, one archived) took 16 requests, 493k cached tokens read and 4,096 written as a script in a sandbox of its own, and 14 to 17, 325k to 424k and 3,109 to 3,709 as tools (`demos/browser-rows`).

## Changing the set

An open chat keeps the tools its context was built with, and they keep running; it has the new ones when it next compacts. So a tool that goes is no longer offered, but stays served for two weeks, and is then deleted with its code ([todo](todo.md) says which and when).

## Measured before

From 8 to 22 Dec 2026, 42,045 calls. 36 stretches of ten rounds, sampled by spend, and judged by two models (72% agreement): 61–72% of rounds needed the model to read and think, 13–24% could have gone with the round before using the tools of the day, 1–4% needed a program, 9–10% went back for output that had been cut. 84% of responses held one call. The work moved from Opus 5.5 to 5.6 at 09:00 on 22 Dec, and that fell from 87% to 42% with it, before any tool of this set was live: compare what the set changed with 22 Dec from 09:00 to 19:30, not with the weeks before. The same measurement runs on 29 Dec.
