# agent-harness

A personal agent harness. [`docs/vision.md`](docs/vision.md) is Max's vision and the driver. Derive what he wants from it; don't treat a sentence in it as a rule. Build the right thing in the spirit of what he said, not what he literally said.

## Docs

- [`docs/dev-loop.md`](docs/dev-loop.md): read before your first change. How to try one, land it, and what happens after.
- [`docs/todo.md`](docs/todo.md): search it for your area before starting work there. The open work, by structure. Add what you find; delete an item in the commit that finishes it.
- [`docs/vision.md`](docs/vision.md): read before deciding what to build or how a concept should work. The user stories, the six structures and the episodes that show a design is right.
- [`docs/plan.md`](docs/plan.md): read before choosing the next piece of work. Milestones, what is next, and what only Max can decide.
- [`docs/glossary.md`](docs/glossary.md): read when a word is unfamiliar, or when naming something in code.
- [`docs/agent-tools.md`](docs/agent-tools.md): read before adding a tool, or changing one or what a program can do.
- [`docs/fast-page.md`](docs/fast-page.md): read before changing what the page, the face or the link costs (CPU, memory, bytes, layout).
- [`docs/themes.md`](docs/themes.md): read before making or changing a theme, the art behind an area's chat windows.
- [`docs/underview-stories.html`](docs/underview-stories.html): read before designing anything that decides what reaches Max (the graph, questions, user actions, the attention scheduler).
- [`docs/opencode-fork.md`](docs/opencode-fork.md): read before building a feature his OpenCode fork had, so the behaviour matches.
- [`demos/README.md`](demos/README.md): read to find the demo that shows what you changed.
- `vision-critique.md`: an outside review of the notes the vision started from. Evidence, not a ruling.

Code says how it works beside the code: each crate's docs open its `lib.rs` or `main.rs`, with diagrams in mermaid, and each script in `dev/` opens with what it does and how to call it. `crates/core` (package `harness-core`) is the model everything else is written in: read its crate docs first.

The tags `archive/*` hold earlier attempts: evidence of what was tried and measured, none of it accepted by Max.

## What is settled

With high confidence, each:

- **Built up incrementally.** The vision's aspects interact pairwise, so a part is prototyped against only a few of the others, imperfect products are accepted, and the whole is integrated and repeated until it behaves well along every dimension.
- **Harness changes just go in.** Max doesn't review them and almost nothing waits for a review: "Justify process based on risk". Where the risk is worth one, an agent that didn't make the change does it.
- **No permission prompts, and no filter on a tool once given.** A prompt is "a denial in all but name". An agent holds only what its role gives it, and a tool it holds always works; to give it more or less, change the role.
- **No tests in the repo** except truly black-box end-to-end scenarios Max can run and watch, which are the demos. Otherwise test by using the harness.
- **The harness is uptime.** Max's page and dictation never drop, and a relaunch onto a new build is seamless. The live brain outranks every agent's work: agents' commands and rehearsing builds yield CPU, disk and memory to it.
- **It is foundational software as well as Max's own harness.** It covers all the essential complexity and relentlessly minimises everything beyond it, across the whole vertical stack.

## Landing a change

There are no pull requests: GitHub is a backup and a place to run slow things, and the `github-*` skills don't apply here.

1. Work in your own clone. Use what you built, once, to see that it works.
2. Commit, then run `dev/check`.
3. `git pull --rebase origin main && git push origin HEAD:main`.
4. That's all: it goes live by itself, and slow checks run later on GitHub. Don't wait for either.
5. Only a change that could lose Max's stored data, or stop his agents with no way back, goes on a branch first, for one agent to read (not run) before it lands.

## How the work runs

The work runs on the harness itself, with the roles in `roles/`. Max wants to redesign this with whoever holds the direction ([plan](docs/plan.md#how-the-work-runs)); until then:

- **One task, one agent, one result.** The agent Max talks to about the harness holds the direction and starts the others, `engineer`s to build and `designer`s to decide a model. It gives each a task sized to one context, and its last message is what the agent above needs to know. Designers run at the highest effort and burn his usage, so an engineer never needs one: if the model is wrong for your task, or you are building a second mechanism for a concept that exists, stop and return that.
- **Models first.** The core concepts are Rust types in `crates/core`, and ideally each concept exists once: when a mechanism is built, ask how the same concept applies to every other aspect. Beyond the core, crates split at reasonable boundaries, for compile speed.
- **Direction comes from design; execution is cheap.** What to build next is back-chained from what Max actually wants. Building is fail-fast: try to get it right first time, expect to have built the wrong thing, try again.
- **Spikes, then integration.** A spike tests one thesis on a branch and is never merged: its result carries what it learned. An integration into `main` is clean and complete, and deletes what it replaces.
- **Parallel streams.** Each engineer works in its own clone, beside the others, owns the region its task names, and pushes its own change. A conflict outside its region goes back to whoever started it. Before searching history in a clone (`git log -S`, `-G`, `-L`), run `git backfill` once: 7 s, where git otherwise fetches each old file by itself and takes minutes.
- **Max's time.** Bring him only what he alone knows: materially different shapes, how consequences rank, what he actually wants, batched. When he's away, a question for him goes to a `max-advocate`, and only what it says is his alone waits. A new feature he can watch lands with a demo. A report to him is the message itself; an image or other file for him goes in `~/agent-harness-workspace/pages/<name>/` on his home machine, linked as `https://harness.maxeonyx.com/pages/<name>/`.
- **He reads the docs as one page,** the dashboard (`dev/dashboard`), rendered from `main` with what is in flight. So what is built, its diagrams included, is described in the crate docs, and stays true there.
- **The harness's own errors** go, once per cause, to a standing engineer in the brain (`dev/tell`, with `dev/errors.md` as its mandate). They are not yours to chase unless your change made them.
