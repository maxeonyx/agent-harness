# The development loop

How a change gets from your clone to Max, and what catches it if it's wrong. It should stay short enough that every agent reads it. Before adding anything here, say what risk it retires and what it costs each change.

1. **Edit, and see it work.** One small thing that shows the change does what it should: a page from `node dev/drive.mjs up`, which rebuilds as you edit, or one demo.
2. **`dev/check`.** Format, lint, types and compile, for what you changed. Seconds for the page, about a minute for the core.
3. **Push to main.** `git pull --rebase`, `git push origin HEAD:main`. No branch, no pull request, no review, nothing to wait for. A branch is for work that several agents share, or that isn't ready.
4. **It goes live by itself.** GitHub builds the release, and within minutes `dev/follow` relaunches the brain onto the newest one, at most every 15 minutes. Max's agents stop for seconds, whatever changed. By hand, for a brain nothing follows: `dev/serve NAME PORT` relaunches it onto your clone's pushed HEAD. To go back to the build before: `~/.local/share/agent-harness/NAME/build/bin/harness-limb relaunch harness-NAME.service previous`.
5. **The slow checks run after, on GitHub** (`dev/scenarios`, by `.github/workflows/check.yml`): one run at a time, on the newest commit. They hold nothing up. When they fail, the harness's engineer is told, and fixes it on main or reverts it.

## When to ask for a review

Only for a risk that can't be undone: a change to how Max's stored data is written or read back, or one that could stop his agents with no way back. One agent reads the diff, with one sentence per concern, and answers. It runs nothing. Everything else is fixed on main.

## What protects Max

- **Before the switch**, the relaunch rehearses the new build beside the running one, only reading his database: it folds his records, his provider answers it, and its page draws his chats.
- **At the switch**, if the new build doesn't open, or dies in its first 3 minutes, the build before takes over again by itself. His records are only ever added to.
- **After it**, the harness's engineer is told of what went wrong, by `dev/uptime-probe` (the harness stopped answering, or its log says an error: `dev/signals`) and `dev/follow` (a relaunch or `main` failed).

The harness's engineer is a standing task in the brain, which wakes for each cause it is told of, once, and fixes it on main: `dev/tell` says how, and `dev/errors.md` is its mandate. If the brain itself is down, it runs outside it. So nobody waits for an error, and none is handed to Max.
