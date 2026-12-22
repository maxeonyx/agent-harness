# brain: the harness on a root task, killed -9 mid-run, carrying on

```sh
demos/brain/run.sh
```

It starts the test brain `brain` (`dev/drive.mjs`) and prints its link: watch it while it runs, and type to a task from its compose box. Every role runs on the scripted model, which costs nothing, and the run takes about 30 seconds. `MODEL=sonnet/low demos/brain/run.sh` runs real agents on `mandate.md` instead: about two minutes and a few dozen requests on the subscription.

What it does:

1. `scratch.sh` makes a git repository, `target/brain-demo/repo`: a Python package with a README that says what it should be, an `AGENTS.md`, and a `check.sh` that runs the tests and then a 15-second "style check".
2. Launch 1 starts the brain on a new database, and Max starts an orchestrator on `script.md` (or `mandate.md`) at a tab (the script runs `examples/act`). The root orchestrator reads the repository, clones it beside itself on the branch `palindromes`, and spawns one scope of two agents: a fork of itself, in the same directory, and a fresh engineer, in that clone. Each writes one module and its tests and runs `./check.sh`; the engineer commits and pushes its branch, and the orchestrator merges it.
3. While an agent's `./check.sh` is running, the script kills the brain with `kill -9 $(cat .drive.ignore/brain/pid)`.
4. Launch 2 (`node dev/drive.mjs up --brain brain` again) starts the brain on the same database, its limbs still running. It folds its records and carries on:
   - the request that was in flight is said to be lost and sent again, reading the prompt cache;
   - the workspaces outlive the brain. Each is a replica with its own log, and keeps running its calls while its link is down; it reconnects to the new brain with the same replica, ships what it recorded meanwhile, and the running `./check.sh` completes as if nothing happened. Had the brain stayed away 15 minutes, the workspace would have stopped its calls, recorded them as interrupted, and exited; a call is unknown only when the workspace died too, before it could record how the call ended.
5. The orchestrator gets both results when the scope closes, runs `./check.sh`, commits, reports, and waits on you: like every task you start, it is a chat with you. `done.sh` says the work is done for you at a tab, the orchestrator marks it done with its `done` tool, and that last turn writes its result. The script prints that result and the repository's log.

To serve a finished run again: `node dev/drive.mjs up --brain brain`. A database whose root is done does nothing but serve. `node dev/drive.mjs down --brain brain` ends it.

What the agents were told, from the store (`entry.content`, cut):

The fork's first message: a neutral answer to the spawn, then its part as user text.
```
[{"content":"Started wordcount, palindromes.","tool_use_id":"toolu_016w…","type":"tool_result"},{"text":"You are now `orchestrator-wordcount`, a fork of `orchestrator`. Everything above is `orchestrator`'s context; from here you do one part of its work, and only that part.\n\nYour part:\nWrite textstats/wordcount.py …
```
