# The development loop

How to try a change, and what happens to it after the push that [`AGENTS.md`](../AGENTS.md#landing-a-change) describes. It should stay short enough that every agent reads it. Before adding anything here, say what risk it retires and what it costs each change.

## Trying it

One small thing that shows the change itself: a demo that still passes shows only that you broke nothing, so if none exercises what you changed, make it happen by hand.

- **A test brain.** `node dev/drive.mjs up` builds your clone, uncommitted work included, and starts a throwaway brain on the scripted model, which costs nothing; `chat`, `log` and `page` drive it as Max would. It ends with the call that started it: to keep it for your next calls, run `node dev/drive.mjs up --hold` in the background, and `down` ends it. The top of the script has the rest.
- **The page.** On that brain, an edit in `crates/face-web/src/page` shows on a full reload, with no cargo build. A page that fails to build says why in `.drive.ignore/NAME/page-build.log`.
- **A demo.** [`demos/README.md`](../demos/README.md) says which shows what you changed.
- **Without building.** The first build in a clone takes a minute or more, and after a change it takes seconds. For a change to a script or a demo, `HARNESS_BUILD=DIR` runs a test brain or a demo on a stored build: take the one a brain runs, `~/.local/share/agent-harness/NAME/build`, since some in the store are demos' builds, broken on purpose. Stored builds are for release, and a clone's own runs slower, so measure speed, and open a copy of Max's real data, on a stored one: `dev/build HEAD` prints yours, from GitHub or by building it, which takes minutes and every CPU.
- **On the real model:** `up sonnet/low`, where the machine is signed in for test brains (`~/.local/share/agent-harness/login.sqlite`): Max's work machine isn't. For one API call on Max's login: `cargo run -q -p harness-provider --bin harness-api -- GET /v1/models`.
- **On his real data:** `dev/snapshot NAME OUT` copies a running brain's database, once per task, never `cp` or sqlite3's `.backup`. A brain on the copy has a limb of its own, and carries on every agent in it: on the scripted model, unless you mean them to work.

`dev/check` then does format, lint, types and compile for what you changed: seconds for a script or the page, a minute or so for Rust. If it says a tool is missing, it says how to install it.

## After the push

1. **It goes live by itself.** GitHub builds the release, and `dev/follow` relaunches each brain that follows `main` onto the newest one, at most every 15 minutes. Max's agents stop for seconds. A push that changes only docs builds nothing. Any change to the source of `crates/core`, `crates/substrate` or `crates/store`, a comment included, makes the next relaunch read all his records again, so batch those.
2. **The slow checks run on GitHub** (`.github/workflows/check.yml`): the whole tree's `dev/check`, then the demos in `demos/scenarios`. They hold nothing up. When they fail, the harness's engineer is told, and fixes it on `main` or reverts it.

Which commit a brain runs is the first line of its log, and `harness-brain --version`. Its deploys, and what each said, are in `~/.local/state/agent-harness/NAME/deploys.jsonl`; why one waits is in `journalctl --user -u harness-NAME-follow`. A brain nothing follows is started, and relaunched onto your clone's pushed HEAD, by `dev/serve NAME PORT`. To go back to the build before: `~/.local/share/agent-harness/NAME/build/bin/harness-limb relaunch harness-NAME.service previous`.

## What protects Max

- **Before the switch**, the relaunch rehearses the new build beside the running one, only reading his database: it folds his records, his provider answers it, and its page draws his chats.
- **At the switch**, if the new build doesn't open, or dies in its first 3 minutes, the build before takes over again by itself. His records are only ever added to, but for a secret an agent takes out of them (`redact`), which going back doesn't bring back. A build from before `35698582` can't open a database that has had one taken out, and its rehearsal says so.
- **After it**, a timer looks at whether the harness answers (`dev/uptime-probe`) and what its log says by build (`dev/signals`), and tells the harness's engineer of each new cause, as `dev/follow` does of a failed relaunch or a red `main`. The engineer is a standing task in the brain, or runs outside it when the brain is down (`dev/tell`), so nobody waits for an error, and none is handed to Max.
- **If the disk dies**, last night's copy of the home brain's records is on Backblaze (`dev/backup`, which has the steps to restore it).

So a mistake is fixed on `main`, and a review is only for what can't be undone: a change to how his stored data is written or read back, or one that could stop his agents with no way back. One agent that didn't make it reads the diff, with one sentence per concern, and runs nothing.
