# brain: a root task killed -9 mid-run, carrying on

`demos/brain/run.sh` starts the test brain `brain` and prints its link: watch it while it runs, and type to a task from its compose box. Every role runs on the scripted model, about 30 seconds. `MODEL=sonnet/low demos/brain/run.sh` runs real agents on `mandate.md`: about two minutes and a few dozen requests on the subscription.

1. `scratch.sh` makes a git repository, `target/brain-demo/repo`: a Python package with a README that says what it should be, an `AGENTS.md`, and a `check.sh` that runs the tests and then a 15-second "style check".
2. Max starts an orchestrator on `script.md` (or `mandate.md`) at a tab. It reads the repository, clones it beside itself on the branch `palindromes`, and spawns one scope of two agents: a fork of itself, in the same directory, and a fresh engineer, in that clone. Each writes one module and its tests and runs `./check.sh`; the engineer commits and pushes its branch, and the orchestrator merges it.
3. While an agent's `./check.sh` is running, the script kills the brain with `kill -9`.
4. It starts the brain again on the same database. The brain folds its records and carries on:
   - the request that was in flight is said to be lost and sent again, reading the prompt cache;
   - the limb outlived it, still running its calls. It reconnects as the same replica and ships what it recorded meanwhile, so the running `./check.sh` completes as if nothing happened. Had the brain stayed away 15 minutes, the limb would have stopped its calls, recorded them as interrupted, and exited; a call is unknown only when the limb died too, before it could record how the call ended.
5. The orchestrator gets both results when the scope closes, runs `./check.sh`, commits, reports, and waits on Max. `done.sh` says the work is done, as he would at a tab, and the orchestrator marks it done with its `done` tool. The script prints the result and the repository's log, and ends the brain.

To look at a finished run again: `node dev/drive.mjs up --brain brain`.
