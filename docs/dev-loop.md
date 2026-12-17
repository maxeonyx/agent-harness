# The development loop

How a change to the harness gets checked, merged and onto the live brains, and how breakage there gets back to an agent. Read it before changing any of that, or before taking one of the tasks below.

Designed on 17 Dec 2026 (NZT). Little of it is built yet: the ladder marks what is, and the versions say what to build, in order. When a task lands, update its row here and the lines of [`AGENTS.md`](../AGENTS.md#how-the-work-runs) it replaces.

## Why

Max, 17 Dec: the build-test-deploy loop is expensive, and it probably lacks "a whole bunch of cheap stuff like linting that would help ensure quality, among many other things". The loop's own record says both.

Nearly all the checking happens at the expensive end. The only cheap checks are `cargo fmt` and `cargo clippy`, run at whatever scope the agent picks and reported in words: 19 of the last 100 PRs mention clippy, at four different scopes, and nothing ties a result to a commit. Verification is running the harness, and a PR gets about four release builds of nearly the same code: the engineer's, the reviewer's, the merger's check, and the relaunch's in the brain's own source clone. Demos that relaunch make a scratch clone and build it from near cold (handover about 6 min, flags 10, relaunch 30). A relaunch is about 3 min of build, then a takeover of 75 s to 6.6 min.

That cost lands on Max's machine. Windows already keeps 2 of its 12 CPUs from the VM (`.wslconfig`), and the agents' slice is capped at the VM's CPUs less one, yet on 16 Dec three of those demo builds at once starved it ("windows audio chugging"); and the VM's disk is the SSD Windows uses, which no cgroup inside the VM can share out. 29 clones hold about 75 GB of target directories that nothing cleans.

And defects got past it that a check costing seconds would have caught, mostly noticed by Max:

| Escape (fix ← cause) | What it did | The cheapest check that sees it | Stage |
|---|---|---|---|
| #360 ← #316 | `st is not defined` in the page's `log.js` for about 14 days; 32 page errors in the journal, 9 of 58 chats stuck | the module's names resolved (`deno check`); a reported page error fails the demo that drove it | inner loop; PR |
| #383 ← #374 | Stop became a WebGL ball without its label; the interrupt and stop-marks demos clicked nothing | every control has an accessible name, checked in every demo run | PR |
| #323 ← #322 | relaunch refused: the new fold rejected a copy of home's database | the new build folds state that older builds wrote | PR; the deploy rehearsal did hold |
| #320 | agents died for days on `400: messages.N.content.0.thinking.cache_control: Extra inputs are not permitted` | the scripted model refuses what the API refuses, in every demo; provider refusals counted by build, and going back from a build that brings new ones | PR; deploy; live |
| #392, #395 | a hostname of Max's home machine in act's certificate check broke relaunch at work | machine names in source | inner loop |
| #341 | skills named in `roles/skills.txt` that don't exist, silently skipped | the loader refuses what it would skip | PR, and at load |
| #356 | the work brain crash-looped 11 times on a range panic (two looks in one millisecond) | a property check of the fold ([question for Max](plan.md#questions-only-max-can-answer)); going back from a crash loop | PR; deploy |
| #371 | 34 defunct children over 10 hours | no process left behind when a demo's brain goes down; child count by build, alarmed | PR; live |
| #400 | `dev/uptime-probe` logged its own errors for hours | a script's errors reaching an agent | live |
| relaunches of 8 and 16 Dec | refused for a missing headless shell (twice) and the usage limit, as if the build were bad | a preflight that holds, and a refusal that says "this machine can't check now" | deploy |
| PR #354, unmerged | every demo still passed with any of eight rules removed | a new demo fails on the build before the change | review |

## The ladder

| Stage | Where it runs | What runs | What it catches | Budget | Built |
|---|---|---|---|---|---|
| Inner loop | the agent's clone, inside `harness.slice` | `dev/check` on what the branch changes; `cargo clippy -p` rather than `check`, so there is one set of artifacts; the page served from disk; any release build through `dev/build`'s lock | format, lints, the page's names and types, shell errors, machine names, secrets, broken doc paths; reports checks weakened | under a minute warm; seconds for a JS change | Yes: `dev/check` (1.2), not yet in `harness.slice`, and 1.2's trial of a fresh engineer using it on the dogfood brain not yet run; on the toolchain and lints pinned in the repo (`rust-toolchain.toml`, `[workspace.lints]`, 1.1). `dev/build`'s lock is 2.4's |
| PR | GitHub's runners, on the PR's head commit | `dev/check --all --scenarios`: everything above for the whole workspace, dependency policy, one release build kept by commit, the smoke scenarios and those the diff declares, relaunch from main's build and back, the corpus of old state folded | the above, plus behaviour the scenarios cover, a control without a name, a page error, a panic, a request the API would refuse, a process left behind, a tab or a turn broken by a relaunch, state older builds wrote that this one can't fold | about 15 min, none of it on Max's VM | Partly: `dev/check --all` with `deps`, and one release build kept as an artifact named by the commit (2.1, `.github/workflows/check.yml`); the scenarios are the rest of [V2](#v2-every-pr-checked-off-maxs-machine) |
| Review | the `reviewer` role, an agent that didn't build it | the PR's checks for its head commit, the diff, the weakened report; CI's build, fetched, not rebuilt; each new demo fails on main's build and passes on the PR's | intent, design, vacuous demos, what tools can't see | agent minutes, no builds | The review exists; the checks it reads, the role and the build store don't |
| Merge | GitHub | a merge commit, which branch protection allows, admins included, only with `check`, `build`, `review` and `main-green` green on the head commit | a verdict or check for a different commit; merging onto a red main | seconds | Partly: `check`, `build` and `main-green` required, admins included (2.1); `review` is 2.5's |
| Main | GitHub's runners, each push to main; nightly | the same command; nightly, every scripted demo | two merged PRs that break each other; demos outside the smoke set; flakes | about 15 min; nightly off the VM | Partly: each push to main runs `check` and `build` (2.1); the nightly run is 2.7's |
| Deploy | each long-lived brain's own machine | a follower takes green main's stored build: preflight, rehearsal on a copy of this machine's state (opening every live chat), switch in a pause, going back from a crash loop or new provider refusals | this machine's state and environment; a build that can't start, dies, or breaks the agents' own calls | no build on the VM; one fold of the copy at idle IO, under 2 min, only when the fold's inputs changed; a read-only window of seconds (both after [3.5](#v3-merged-means-live); until then a full fold at rehearsal and takeover, at most one relaunch an hour) | Relaunch, rehearsal and going back within the 3-minute watch are built (`crates/limb-builds`), and following green main (`dev/follow`, 3.1); the rest is [V3](#v3-merged-means-live) |
| Live | `dev/signals`, read by `dev/uptime-probe` | per build, from the journal: page errors by signature, panics, restarts, task failures, provider refusals, error lines; processes, defunct children, memory, open files, disk; CPU, memory and IO pressure | what only time and real use show | near free | Yes: `dev/signals`, and the probe's pressures and wakes (4.1), on each machine where `dev/uptime-probe install` has run |
| Long runs | Max's VM, `dev/long` | one run at a time, at one core and idle IO, on a stored build of main: soaks of hours | leaks, slopes, times on the phone profile | never more than one core | No (V4) |
| Learn | each PR that fixes an escape; the loop's holder | its Escape section: the cheapest check that would have caught it, and that check; review findings counted by kind | the loop's own gaps | a paragraph | No (V4) |

## What "cheap checks" means here

Linting is one case of a general one: everything the harness reads at run time, and every name that crosses a file or a language, has a reader that can run ahead of time, and the loop runs each reader at the earliest stage that can see the defect.

- Rust: the compiler and clippy, with the lints kept in the repo and the toolchain pinned.
- The page's JavaScript: name, import and type resolution (`deno check`) and lint (`deno lint`), with no build step added to what ships.
- Shell (`dev/`, demos): shellcheck.
- Names across files: skills and tool sets in roles (the brain's own loader, refusing what it would otherwise skip), repo paths, links and commands in docs, demo rows in `demos/README.md` against demo directories.
- The provider's contract: the scripted model refuses each request shape the API is known to refuse, so every demo checks the requests it drives.
- Persisted state: the new build's fold, run on state that older builds wrote, and the older build's fold on what the new one writes.
- The protocol between a tab and a brain of another build, in both directions: a relaunch onto the PR's build and back, with a tab open.
- The running page and brain, in every demo: no reported page error, no panic, every control named for assistive technology, no process left behind.
- Dependencies: advisories, licences, banned, duplicate and unused crates (`cargo deny`, `cargo machete`), and `--locked` builds.
- The diff itself: secrets (`gitleaks`, and GitHub's push protection before that), machine names, home paths and `/tmp` in source (the environment is read only at the edges), and a report of every check it weakens.

## What shapes it

1. **Each check runs at the cheapest stage that can see its defect.** Locally, only what the branch affects; on GitHub, everything, again.
2. **One command, `dev/check`, at every stage.** CI only installs the tools and calls it, so no check runs in one place only.
3. **A commit is the unit of evidence.** Each check result, build and deploy is keyed by commit, made by a machine, made once, and reused downstream: GitHub's checks and statuses for results, `~/.local/share/agent-harness/builds/COMMIT/` for builds, git notes (`refs/notes/budgets`) for the numbers scenarios measure. Nobody reports "clippy passed" in words, and nobody rebuilds what CI built.
4. **The checks every run should make live in the one driver**, `dev/drive.mjs`, and the scripted model, so each of the hundred demos makes them without writing them.
5. **The heavy stages run off Max's machine.** CI runs on GitHub's runners, free because the repo is public. His VM keeps the inner loop, each brain's deploy rehearsal, which needs that machine's state, and the long runs, one at a time at one core. A release build on the VM takes one machine-wide lock, so two take turns rather than split the CPUs and memory.
6. **Weakening a check is visible, and waits on no one.** `dev/check` reports it, the PR says why, and CI labels it for Max's review after the merge. Harness PRs never wait on him.
7. **Deploy follows green main on every long-lived brain.** Nobody decides it ("Merged but not deployed is wasted time", Max, 14 Dec): batches come from merges that land during a relaunch, and the switch waits for a pause in his use. It holds, saying why, on a red main or an undeclared one-way change.
8. **The machine stays shared by the operating system, with a small reserve.** Windows keeps 2 CPUs; `harness.slice` keeps its weights, IO weight, memory ceiling and its quota of the CPUs less one (built: `yield_to_the_harness`, `dev/host-io`). Max: "small reserve not large at each level". The loop gets cheaper by doing less, not by reserving more.
9. **Every escape is asked for the cheapest check that would have caught it**, in the PR that fixes it.
10. **One holder for the loop.** The chat `dev/uptime-probe` wakes (named when it is installed, and in `AGENTS.md`) holds the loop: the live alarms, a red main, a held deploy, the loop panel, review findings seen twice, and Max's review list. Each of those wakes it; nothing about the loop waits on someone happening to look.

## Versions

Each version is something Max feels. Each task fits one engineer's context, names its region, and ends in a check that says it's done. Before a version's first task starts, the orchestrator re-reads it against what the version before taught (its numbers, its escapes, its friction) and edits it here. The later versions are specified now rather than left as cards because they answer what Max has already said (deploys as soon as they can be, his machine starved), their streams run in parallel with V1 and V2, and harness work waits on no one.

### V1: Cheap checks before review

Max feels: the kind of #360 (an unknown name on his page for two weeks) and #392 (his machine's name in a cert check) stops reaching him, and reviews stop spending turns on what a tool can say.

It removes: review findings at lint level, the question of which clippy an author ran, and the inner-loop escapes above.

**1.1 Toolchain and lints in the repo.** Region: `rust-toolchain.toml` (new), `Cargo.toml`, `crates/*/Cargo.toml`, `clippy.toml` (new), and the code the lints flag.
- Pin `rust-toolchain.toml` to the current stable release (components clippy and rustfmt, target `wasm32-unknown-unknown`). From Rust 1.90 that also links with lld on x86_64 Linux, which shortens every relink of the big binaries. If the newer clippy flags more than fits this task, pin 1.88 here and bump in a follow-up.
- `[workspace.lints]` denies clippy's `unwrap_used`, `dbg_macro`, `todo` and `unimplemented`, and every crate takes `[lints] workspace = true`. Max, 14 Dec: "a poorly explained panic, that's not okay. The code needs to be exemplary": an `expect` says why it can't fail. The limb crates keep their stricter denies. `clippy.toml` allows unwrap in tests. There are 107 `.unwrap()` today.
- `--locked` on every cargo command under `dev/`, `demos/` and `crates/limb-builds`.
- Done when: `cargo clippy --locked --workspace --all-targets -- -D warnings`, and clippy of `harness-face-tab` for wasm32, pass on the pinned toolchain; `cargo fmt --all --check` passes; an `.unwrap()` added anywhere fails clippy. It lands first and alone, since it touches every crate.
- Rolling out a toolchain bump (this one and each later one): sccache keys on the rustc version, so every clone, relaunch and nested wasm build misses the cache at once, and each clone's `target/` keeps the old artifacts beside the new. Batch a bump like a relaunch, land it at a quiet moment on Max's machines, and let V5's `dev/reclaim` reclaim the old targets. On each machine, install the toolchain before its first relaunch onto the bump, or that relaunch fetches it inside its build and then builds cold: `rustup toolchain install 1.100.1 --profile minimal -c clippy,rustfmt -t wasm32-unknown-unknown`. A cargo that isn't rustup's ignores `rust-toolchain.toml`.

**1.2 `dev/check`.** Region: `dev/check` (new), `deno.json` (new), `.gitleaksignore` (new), `dev/check.baseline` (new), `AGENTS.md` (How the work runs), `roles/engineer.md`, `roles/orchestrator.md`.
- A node script with no packages. `dev/check` checks what the branch changes against its merge base with `origin/main`, plus uncommitted changes. `--all` checks everything (what CI runs). `--scenarios` adds V2's steps, and comes with them in 2.6. `--update-baselines` rewrites the baseline when it has gone down.
- Steps, each named, timed and shown against its budget (kept in the script), the independent ones concurrently:
  - `rust-fmt`: `cargo fmt --all --check`.
  - `rust-lint`: clippy with `-D warnings` on the changed crates and their reverse dependencies (from `cargo metadata`), or the whole workspace when `Cargo.toml`, `Cargo.lock` or the toolchain changed; `harness-face-tab` for wasm32 too when affected.
  - `js-lint`: `deno lint`, with `deno.json` covering `crates/face-web/src/page`, `dev` and `demos`, and excluding the vendored marked, DOMPurify and highlight.js.
  - `js-types`: `deno check` with `checkJs` and the DOM library, on the page and, when one changes, on every Node script under `dev/` and `demos/` (a script can break its importers), which a lint can't check for unknown names. Zero allowed of unknown names, missing exports and unresolved modules (TS2304, TS2552, TS2305, TS2614, TS2307). The rest (187 when it landed: 88 in the page, 99 in the Node scripts, mostly properties of untyped values) are counted by file and code against `dev/check.baseline`, and a count may only go down.
  - `shell`: `shellcheck -S error` on the shell scripts in `dev/` and `demos/`.
  - `literals`: machine names, `/home/` paths, user names and `/tmp` in `crates/`, `dev/` and `roles/`. Its exceptions are a list in the script.
  - `secrets`: `gitleaks` on the diff, the branch's commits and uncommitted changes; with `--all`, the whole history.
  - `names`: every relative link, and every repo path in backticks, in `AGENTS.md`, `docs/*.md` and `roles/*.md` resolves, and every `dev/` command they name exists and is executable; each row of `demos/README.md` names a demo directory, and each demo directory has a row.
- Two reports that never fail. `weakened` lists what the diff adds of: lint `allow`/`expect` attributes, `deno-lint-ignore`, `@ts-ignore`/`@ts-expect-error`/`@ts-nocheck`, baseline growth, literal and secret exceptions, deleted demos or demo lines, scenarios leaving `demos/scenarios`, and `|| true` in demos. `size` counts changed lines without `Cargo.lock` and vendored files, and over 800 asks the PR to split or say why.
- A missing tool fails the check with its install line (`nix profile install nixpkgs#deno nixpkgs#shellcheck nixpkgs#gitleaks`). A step that skips silently is the failure of #341.
- Each run appends a line to `~/.local/state/agent-harness/checks.jsonl`: commit, dirty or not, arguments, and each step's result and seconds.
- Fix the `deno lint` problems (62 when it landed; `deno.json` leaves out three rules for the Deno runtime or that would change behaviour, and `dev/check`'s top comment says why); the type errors go into the baseline.
- Instructions. In `AGENTS.md`, "Checks are `cargo fmt` and `cargo clippy`, nothing more" becomes: `dev/check` is the gate; an engineer runs it before handing off and hands over a commit, not a claim; engineers still write no tests; an `expect` says why it can't fail, or, where it can, what failed and where, in words a reader of the panic understands, and code that can fail returns the error instead. In `roles/engineer.md`, "Don't spend your time on testing: build, check it works by running it, and move on" becomes "Write no tests. Before you hand off, run `dev/check` and use what you built; hand over the commit, and say what you tried by hand. An `expect` says why it can't fail, or what failed and where; where it can fail, return the error." `roles/orchestrator.md` says a hand-off is a commit with `dev/check` green.
- Done when: on main, `dev/check --all` passes warm in under a minute (the PR states the number), and `dev/check` on a one-file JS change takes seconds. Each of these, seeded on a branch, fails it, naming the file and line: `st` undefined in `log.js` (#360); an import of a name a module doesn't export; `mx-hv-mj.local` in a crate (#392); a fake token in a file; a broken doc link; a demo directory without a README row; a shell syntax error in `dev/`. An added `#[allow(clippy::unwrap_used)]` shows under `weakened`. And a trial: a fresh engineer, given a one-file task on the dogfood brain with the new instructions, runs `dev/check` and hands over a commit; the task's checker reads its transcript to confirm it, and fixes the instructions where it didn't.

### V2: Every PR checked off Max's machine

Max feels: the full check, a release build and the scenarios run on every PR on GitHub's machines, not his VM. A regression like #374's fails on its PR, before merge, and every PR he reads shows its result and its reviewer's verdict.

It removes: the reviewer's and merger's release builds, merge-time workspace builds on the VM, near-cold demo builds, per-brain source clones, verdicts that live only in chats, and demos that rot unrun.

**2.1 CI runs `dev/check`.** Region: `.github/workflows/` (new), `dev/check` (the deps step), `deny.toml` (new), the repo's settings and branch protection.
- Runs on pull requests and on pushes to main; a newer push to a PR cancels its older run. It installs the pinned toolchain, deno (pinned), shellcheck, gitleaks, and `cargo-deny` and `cargo-machete` as prebuilt binaries, with a cargo cache keyed on `Cargo.lock`, then runs only `dev/check --all`. `--all` gains the `deps` step: `cargo deny check` (advisories, sources, licences allowed from those in the tree today, since the repo is MIT and public, and bans, with duplicate versions printed rather than failed, since each one is compile time) and `cargo machete`.
- Unless the change is docs only, it builds the release once (`cargo build --locked --release --workspace --bins --example act`, the command relaunch uses, so features never differ) and uploads the binaries and roles as an artifact named by the commit.
- `main-green`: each run on main ends by posting a `main-green` status, its own outcome, on the head commit of every open PR, and each PR's run posts it from main's newest finished run. A PR labelled `fixes-main` always passes it.
- Branch protection on main requires `check`, `build` (the release build, so a merge can't break relaunch) and `main-green` on the head commit, from GitHub Actions, and applies to admins, so a merge past the checks takes a deliberate API call rather than a slip. It is a guard against mistakes, not against a misbehaving agent: the token that turns protection off is Max's admin token, which every agent holds. When GitHub's runners are down, the loop's holder turns protection off, says why in the PR, and turns it back on. `dev/uptime-probe` reads main's protection settings (4.1), and settings that differ from these with no announcement from the holder wake it and go on Max's review list.
- GitHub's secret scanning and push protection are on (free for a public repo), so a known token format is refused at the push, before any run shows it.
- Done when: a PR shows `check` and `main-green`; a PR seeded with one of 1.2's defects goes red, naming it; a push of a fake GitHub token is refused; `cargo deny` runs all four; with main red, an open PR's `main-green` goes red and its merge is refused; the run's time is in its summary; the artifact downloads and its `harness-brain --version` names the commit.

**2.2 What every demo checks.** Region: `dev/drive.mjs`, the test brains' shutdown, `crates/provider/src/scripted.rs`, and the demos this surfaces.
- A run of `drive.mjs` fails, printing the evidence, on: a page error the brain logged (the page reports handled errors there; today `drive.mjs` fails only on uncaught ones, which is why #360's 32 errors were read by no one); a panic or error line in a test brain's log; an interactive element without an accessible name (CDP's accessibility tree); a process of a test brain left behind, or defunct, at `down`.
- The scripted model refuses, as the API would, a request that breaks a rule the API is known to enforce: a list in `crates/provider`, each rule with the 400 it came from, starting with #320's (`cache_control` on a thinking block). A new 400 seen live adds its rule in the PR that fixes it.
- Run every scripted demo once; fix what surfaces, or add a line to `docs/todo.md`. If it is a lot, return it as a second task.
- Done when: reverting #383's fix, or #360's, or #320's, makes an existing demo fail.

**2.3 The loaders refuse, and a check needs no model.** Region: `crates/brain` (role and skill loading, `gate.rs`).
- Loading roles and skills refuses an unknown tool set, skill or role name, naming the file and line. A skill missing on this machine is a loud line in `/view` and at the agent's start, never a silent skip (#341).
- `harness-brain --check` takes which pathways to run, so a check can fold, decide and serve a database with no model call.
- Done when: a misspelt skill name fails `--check`, naming it; `--check` with fold, decide and serve runs with the network off.

**2.4 The build store.** Region: `dev/build` (new), `crates/limb-builds` (`install`, relaunch's build, pruning), `dev/drive.mjs`, `dev/serve`, the demos that make scratch clones (handover, flags, relaunch, deploy, words-old-record). After 2.1.
- `dev/build COMMIT` (or `--pr N`) puts a build in `builds/COMMIT/`: CI's artifact when there is one; otherwise it builds in one machine-wide builder clone (`~/.local/share/agent-harness/source`, replacing each brain's `NAME/source`). `dev/build --here` builds the clone it is run in, for uncommitted work. Every release build on the VM goes through it and takes one machine-wide `flock`, so two take turns rather than split the CPUs and memory; inner-loop clippy and dev builds don't.
- `drive.mjs` takes `--build DIR`, and otherwise builds through `dev/build --here`. The demos that made a scratch clone take builds from the store, and their scratch target directories go. Relaunch takes a stored build when there is one, and keeps building locally as the fallback, so a deploy never depends on GitHub.
- Pruning keeps what a brain runs or links to, the newest few main builds, and anything under a day old.
- Done when: the handover demo's second run builds nothing; a relaunch of the work brain onto a main commit runs no cargo build on the VM; two `drive.mjs up` runs in different clones, started together, build one after the other.

**2.5 The reviewer role.** Region: `roles/reviewer.md` (new), `AGENTS.md` (the review lines), `roles/orchestrator.md`, branch protection. After 2.1 and 2.4.
- The reviewer is given the task statement and the diff, not the author's reasoning. It waits for the PR's checks (`gh pr checks --watch`) and reads them, never the author's report. It runs CI's build of the PR from the store (`dev/build`), never building it. Each new or changed demo must fail on main's build and pass on the PR's. It requires the PR to justify each `weakened` line, and asks what the author checked by hand and where that is now (a scenario, or the reason it isn't). It hunts for what is missing, weakened, or will break on relaunch or in the page, and for docs and models left stale (a finding reviews keep making).
- Its verdict goes on the PR as a comment, and as a `review` status on the head commit, which branch protection then requires. A push after the review needs a new one. Each finding in the comment names its kind from a short list in the role (lint-level, stale doc or model, vacuous demo, missing case, security, relaunch, page), which 4.2 counts.
- Done when: a PR merges only with `check`, `main-green` and `review` green on its head; a review of a seeded PR with a demo that passes on main's build sends it back; and a trial: a fresh orchestrator on the dogfood brain, given a small task, delegates it to an engineer and a reviewer, and their transcripts show the engineer handing over a commit with `check` green and the reviewer reading the checks and the stored build, never building. The task's checker reads them and fixes the instructions where they fell short.

**2.6 Scenarios in CI, by declaration, nightly, and the corpus of old state.** Region: `dev/check` (the scenarios, budgets and corpus steps), `demos/scenarios` (new), the workflows, a demo that the face refuses another site. After 2.2, 2.3 and 2.4.
- `demos/scenarios` lists scenarios, a line each: `NAME [PATH...]`. One with no paths is in the smoke set and runs on every PR; one with paths runs when the diff touches them (the fast page's quick soak, `demos/soak --quick`, declares `crates/face-web/src/page/`); every demo the PR adds or changes runs too. That is the gate for a PR's declared checks: `dev/check --scenarios` runs them on the commit's build, each with its timeout, on the scripted model, and the result is the `check` context on the commit, each scenario named in its summary.
- The smoke set, about six to start, comes from the controls Max uses most (chat, stop, interrupt, dictation, the composer), the escapes above, and one showing the face refuses a request and a link from another site's page (127.0.0.1 and the `Origin` check in `face-web/src/http.rs` are built; nothing shows them). A demo is listed only once it has been seen to fail with its feature broken (#354 found demos that pass anyway).
- Budgets by commit. A scenario prints `budget NAME VALUE UNIT LIMIT` lines; a value over its limit fails it, and `dev/check` shows each beside main's last value. The budgets that are times stay off shared runners, which make them noisy; counts (bytes, wakeups, layouts) don't depend on load. On main, CI adds the numbers to the commit's note in `refs/notes/budgets`, one JSON line each (scenario, name, value, unit, limit, where it ran), so a slope shows before it breaches.
- No retries on the PR path: a smoke failure fails the PR. Nightly on main, CI runs every scripted demo, with results by commit. A demo that fails and then passes on the same commit is flaky: it is marked `quarantined DATE` in the list, gets a line in `docs/todo.md`, and wakes the loop's holder, who owns its fix. It runs without failing the check for 7 days, then gates again whether fixed or not; leaving the smoke set takes a PR that says why, which `weakened` shows. A third quarantined demo at once fails the nightly.
- The nightly run keeps its test brains' databases as the corpus of old state, as an artifact. Each PR's check folds the latest corpus with its own build (`--check`: fold, decide, serve), and main's build folds the databases the PR's scenarios wrote. A new build that can't fold old state fails; an old build that can't fold the new state is a one-way change, which is allowed and labelled `state-format`, and the PR must say what going back from it costs.
- The job gives the harness what it needs on an Ubuntu runner: a systemd user manager (`loginctl enable-linger`) and Chromium for `drive.mjs`. Whether the harness runs there is not known yet. If it can't, return that as a finding about its portability; the fallback is the scenarios running on the VM in the long-run slot (4.3) for each main commit, with the PR path keeping the check and the build.
- Done when: the smoke set passes on a runner; a branch removing the Stop button's `aria-label` fails its PR; a fold rule made stricter on a branch fails its PR on the corpus (#322's kind); a scenario declared for a path runs only when the diff touches it; a budget over its limit fails; main's commit carries its note; a demo made to fail one run in two is quarantined by the nightly; the PR states CI's wall time.

**2.7 Relaunch mid-work, both ways.** Region: `demos/relaunch-midwork` (new), and the page and face fixes it surfaces. After 2.4 and 2.6.
- Max keeps tabs open across deploys, and with deploys following main a tab meets many builds, and older ones when a build is gone back from. On main's build, a test brain has a scripted agent mid-turn and a tab open with a draft in its box; it relaunches onto the PR's build, then goes back.
- It checks: the agent's turn carries on across both relaunches, with no call run twice on a two-way pair; on each brain the tab keeps working until it reloads (rows arrive, a send lands), reloads only when idle (`reloadIfIdle` in `tab.js`), and has its draft back after; a tab already on the PR's page keeps working against main's brain until it reloads again, modules it imports late included (`/page/<build>/` names a build the older brain doesn't serve); and 2.2's checks hold throughout.
- It is in the smoke set, so every PR is relaunched onto from main and back.
- Done when: it passes from main to main; a branch renaming a row field the page reads fails it; a branch adding a module the page imports late either works against main's brain or fails it, saying so.

### V3: Merged means live

Max feels: a fix reaches his page soon after it merges, with nobody asking. The switch never comes while he's dictating, and a build that crash-loops or breaks the agents' calls is gone without him, its panic explained.

It removes: the agent turn spent deploying, the "is another chat relaunching?" check, merged-but-undeployed time, the VM's deploy builds, and environment refusals counted as bad builds.

**3.1 Follow main.** Region: `dev/serve`, `dev/follow` (new), `AGENTS.md` (Deploys are batched). Can be built at once; turn it on only once 2.1 is in.
- `dev/serve NAME PORT --follow` adds a user timer, every 2 minutes, running `dev/follow NAME PORT`. When the newest main commit whose checks passed isn't in the running build (`/view`'s source) and no relaunch is in flight, it relaunches onto it, taking its build from the store (2.4) when there is one. One runs at a time, merges during a relaunch go in the next one, and a commit marked bad (3.3) is skipped.
- It holds, with the reason in the deploy log, and wakes the loop's holder once per cause:
  - when main's newest commit is red: it stays on the last green commit, and the hold names the failing run. The holder reverts the PR that turned main red first (labelled `fixes-main`) and fixes it after.
  - when the rehearsal finds a one-way change that no PR it brings declared (`state-format`, from 2.6): that is an escape, since CI's corpus should have seen it.
- A declared one-way commit deploys with relaunch's `one_way`, alone: the follower moves onto the commit before it first, so going back from it costs only its own records. The way back is never refused: it skips what the older build can't read and may run a call twice, which Max accepted on 31 Oct ("Sending two is better than bricking"); the records stay in the log for a fixed build to read.
- Until 3.5 lands, each relaunch costs a full fold at rehearsal and at takeover (50 to 390 s each), so the follower relaunches at most once an hour, and the pause in 3.2 is 10 minutes rather than 2.
- Each deploy appends a line to `~/.local/state/agent-harness/NAME/deploys.jsonl`: the commit, the PRs it brings, each stage's start and end, the outcome and its reason, and any hold. A stage over the Deploy budget in the ladder wakes the holder. Agents read the log, and the dashboard shows merge-to-live time from it.
- In `AGENTS.md`, "Deploys are batched" and its journal check become "deploys follow main", with where to read them.
- Done when: a merge to main moves the work brain onto it within one tick plus the relaunch, with no agent acting; two merges a minute apart make one relaunch; a red main holds it and wakes the holder; an undeclared one-way commit holds it; the deploy log has every stage with its times.
- Built: `dev/follow`, installed by `dev/serve NAME PORT --follow CHAT` (CHAT the holder, named at install as `dev/uptime-probe install` names it), not yet turned on for `work` or `home`. Relaunch takes only a commit that contains all of main, so on a red main the follower stays where it is rather than moving to an older green commit, and a declared one-way PR deploys alone only when it is the whole batch; otherwise it holds and the holder decides. Letting relaunch take a main commit that descends from the running build would close both.

**3.2 Switch in a pause, and hold rather than refuse.** Region: `crates/limb-builds` (relaunch), `crates/brain` (Max's last input), the page's relaunch stage.
- The rehearsal starts at once. The takeover waits until Max has made no input for 2 minutes (no page input, no dictation, no message), and the page shows the new build ready and waiting; a click on it switches at once. After an hour waiting, the switch takes the first 30 s with no input and no dictation open, so a busy Max delays a deploy but never blocks it. `now` skips the wait, for going back and for agents testing relaunch.
- A preflight runs first: the headless shell is present, the disk has room, the provider answers a token count. What fails there holds the relaunch with its fix named, rather than refusing the build. A refusal after it says which kind it is: the build is bad (its gate on the copy failed, the page threw, the readback differs), or this machine can't check now. `dev/follow` retries the second kind every 30 minutes and wakes the holder once per cause.
- Done when: a relaunch while dictation is recording waits, then switches after the pause; with input every minute, it switches within the hour and a bit; with the headless shell moved away, a relaunch holds before rehearsing, naming the install command.

**3.3 Go back from a bad build, and explain the panic.** Region: `dev/serve` (its units), `crates/limb-builds`, `crates/brain` (a panic hook, where it catches panics), `Cargo.toml` (`[profile.release] debug = "line-tables-only"`). After 4.1.
- First, supervision. After every handover systemd logs "Supervising process … which is not our child. We'll most likely not notice when it exits". The user manager is a subreaper, so the candidate should become its child once the old brain exits, but nothing has shown it. On a test brain after a handover, kill the brain and confirm its unit starts it again. If it doesn't, make the unit supervise a handed-over brain before the rest of this task, or return it if that isn't small.
- A build is bad when it starts three times within 10 minutes, counted from the brain's opening lines in the journal rather than systemd's counter, or when within its first hour the agents' provider calls get a refusal (a 4xx other than rate, usage or sign-in) whose signature no build before it had (`dev/signals`, 4.1). Under follow-main, a build that breaks the agents' calls also stops the agents that would fix it, so going back can't wait for one. Then: start the build before it (staged builds are kept), never twice in a row; mark the commit bad (`builds/COMMIT/bad`, with the evidence) so the follower skips it until main moves past it; and wake the holder with the evidence and the build.
- A panic hook logs the build, the file and line, a backtrace, and what the brain was handling.
- Contain a panic to the task it belongs to. Today one `catch_unwind` around `brain.run()` (`crates/brain/src/main.rs`) turns any panic into the whole brain's exit; tool calls already run in limbs, whose crates deny panics. Catch a panic where the work is one task's alone and leaves no shared state half-changed (deciding a task's next step, building its request, handling one face request), failing that task or request with the panic's file and line. The fold and the store stay fail-stop: going on past a half-applied record is the caching class of bug Max won't have, and going back answers it. If the brain has no such boundary, return that.
- When the brain is down, the way back by hand is one command, in `AGENTS.md`.
- Done when: a killed handed-over brain restarts; a test brain whose build panics 20 s after opening is back on the build before it with nobody acting, the follower doesn't move it forward again, and the woken chat has the panic with its file, line and what it was handling; a build whose scripted provider refuses every request with a new 400 is gone back from the same way; a panic seeded in one task's deciding fails that task and leaves the others running.

**3.4 The rehearsal opens every live chat.** Region: `crates/limb-builds` (the rehearsal's page load). After 2.2.
- The rehearsal's headless page opens each live chat of the copy and applies 2.2's checks (page errors, accessible names), refusing the build on what fails.
- Done when: a rehearsal of a build carrying #360's bug refuses it.

**3.5 Fold only what changed.** Region: `crates/brain`, `crates/substrate`, `crates/limb-builds`. Design first: hand it to a designer, with the "How to design this" section in its brief.
- Each relaunch folds the whole database twice on Max's VM: the rehearsal on a copy, then the candidate during takeover while the old build serves read-only (51 s typical, 389 s once, on 16 Dec, which starved the disk and dropped Max's dictation). With a deploy on every merge, that is the disruption left. Two directions to weigh: the candidate continues from the rehearsal's fold and folds only the records written since; and a seed keyed by the fold's inputs (the crates the fold is built from, `Cargo.lock`, the toolchain) rather than by build, so a deploy that doesn't change the fold folds only the tail at both stages. It meets the seeds item in [`todo.md`](todo.md#substrate-s1).
- Done when: the takeover's read-only window is seconds on the work brain; a deploy of a page-only change does no full fold; the state is checked equal to a full fold, as `--refold` checks a seed; and 3.1's hourly limit and 10-minute pause go.

### V4: Breakage reaches an agent before Max

Max feels: he stops being the one who notices. A page error, a panic, a leak or the agents' calls failing on a live brain wakes an agent within minutes, with the message and the build.

It removes: #360's 14 days of page errors in a journal nobody read, #320's days of dying agents, #371's leak found by hand, #400's script failing for hours, and a full disk found mid-deploy.

**4.1 Signals by build.** Region: `dev/signals` (new), `dev/uptime-probe`, `crates/brain` (its log lines for task failures and provider refusals, if they don't carry status and cause), `AGENTS.md` (who holds the loop).
- `dev/signals NAME` reads, from the brain's journal since its build opened (the build is the log's first line): page errors grouped by signature, panics, restarts, task failures by cause, provider refusals by status and signature, and error lines per unit; and from `/proc`: processes, defunct children, memory and open files; and the disk's use. It prints this build against the one before. It needs no running brain, so it works in a crash loop; it is how an agent reads the live brain's health, and how 3.3 judges a build.
- `dev/uptime-probe` adds CPU and memory pressure and the number of running compilers to the IO pressure each 10 s line already has, so peak load in Max's hours is on record.
- At its 5-minute press, `dev/uptime-probe` runs `dev/signals` and wakes the holder, as it already does after three failed probes, on a page error, panic or provider refusal signature new to this build, more than 5 defunct children, disk over 85%, or a command of its own writing to stderr.
- `AGENTS.md` names the chat the probe wakes as the loop's holder, and what wakes it.
- Each probe reads main's branch protection (`gh api repos/maxeonyx/agent-harness/branches/main/protection`, once every 10 minutes) and compares it with 2.1's settings; a difference the holder didn't announce in a PR wakes the holder and goes on Max's review list. Since protection can go off and back on between probes, each new merge on main whose PR head lacked a green `check` and `review` is flagged the same way.
- Done when: a page error seeded in a test brain's page wakes the holder within 5 minutes with the message and build, once per signature; a provider 400 does the same; the uptime log has the pressures.

**4.2 Learn from escapes and findings, and Max's review after the merge.** Region: `AGENTS.md`, `roles/reviewer.md`, `dev/dashboard`, the workflow. After 2.1 and 2.5.
- A PR that fixes something which got past the loop gets the label `escape` and an Escape section: the PR that caused it, how long it lived, who noticed (Max, an agent or a check), the cheapest check that would have caught it and at which stage, and the check it adds, or why none.
- Review findings: the workflow counts the kinds in reviewers' verdict comments (2.5) over 30 days, and a kind seen twice wakes the holder to turn it into a check, as an escape would.
- CI labels PRs for Max's review after the merge (nothing waits for it): `weakens-checks`, `new-dependency` (new crates in `Cargo.lock`), `deploy-machinery` (`crates/limb-builds`, `dev/serve`, `dev/follow`), `state-format` (from 2.6), and `security` (what renders agents' content in the page and its sanitising, the face's HTTP and `Origin` handling, `roles/` and the brain's role loading, the workflows). The author or reviewer adds `direction` when a change picks a UX or design direction Max hasn't seen, which no path can tell.
- Max's review list is one section at the top of the dashboard he already reads, held by the loop's holder: at most 7 items shown, most consequential first, each the PR's link and one line on what to look at. An eighth labelled PR doesn't push one out: the section shows "N more", linking the whole list, and the holder is woken to fold items on one area into one, or say which it ranks below the seventh. An item leaves only when Max marks it read, or after 30 days live with no signal or escape against it, counted on the panel as lapsed; nothing leaves uncounted.
- The dashboard gets a loop panel: escapes in the last 30 days by who noticed (Max's share should fall), CI time at p50 and p90 with its re-runs, merge-to-live time and time held, red-main time, `dev/check` time at p50 and p90 from `checks.jsonl`, peak load by hour from the uptime log, and each budget's slope from `refs/notes/budgets`. A stage over its budget at p90 for a week wakes the holder with it; a check that hasn't failed in 3 months and costs over 30 s is a candidate to move later or remove.
- Done when: the panel shows the escapes above (their PRs labelled), last week's numbers and the review list; a finding kind seeded in two verdicts wakes the holder.

**4.3 The long-run slot.** Region: `dev/long` (new), its timer.
- `dev/long NAME -- COMMAND` runs one long run at a time on the machine (a second waits on its lock), in a transient unit in `harness.slice` at one core (`CPUQuota=100%`), idle IO and `Nice=19`, under a memory ceiling, on a commit's stored build (2.4). It is started by hand, or by a timer on main once a version's PRs are in. It posts a `long` status on the commit, adds the run's budget lines to the commit's note in `refs/notes/budgets`, and on a breach wakes the holder and adds a line to `docs/todo.md`. It is the slot the fast page design's 8-hour soak asks for (its Checks section, on branch `MC-fast-page-design`).
- Done when: an 8-hour `demos/soak` leaves Max's machine responsive (the uptime log shows no outage and no rise in pressure), its numbers are on main's note, and a second long run waits for it.

### V5: Builds do less

Max feels: his VM is busy less often, his disk comes back, and engineers turn around faster.

It removes: a release LTO wasm build on every core edit in every profile and clone, a brain recompile on every `git add`, and 75 GB of stale targets.

**5.1 The tab is built once per content.** Region: `crates/face-web/build.rs`.
- Every change under `face-tab`, `core` or `substrate` re-runs a nested release build of the tab with LTO and one codegen unit, separately for check, clippy, debug and release, in each clone. Key the built wasm by a hash of its inputs (those sources, `Cargo.lock`, the toolchain, and whether the outer build is release) in a machine-wide cache (`~/.cache/agent-harness/tab/`), built under a lock in one shared target directory, with LTO and one codegen unit only for a release outer build. Under clippy, which runs nothing, an empty placeholder will do; the top comment says so.
- Done when: with times before and after in the PR, a clippy after a core edit that another clone has already built builds no wasm, `drive.mjs up` serves a working page, and a release build's tab is unchanged.

**5.2 A commit doesn't recompile the brain.** Region: `crates/brain/build.rs` and what reads `HARNESS_SOURCE`.
- The build id re-runs `brain/build.rs` on every change to git's HEAD or index, which recompiles the brain crate. Keep the id exact, `+dirty` included, since agents read it to know whether a brain runs their uncommitted change, while recompiling no library: for example the id in a tiny package only the binary uses, or written beside the build by `install`.
- Done when: after a `git add` of an unrelated file, `cargo build -p harness-brain` relinks without compiling the brain library, and `harness-brain --version` is still right.

**5.3 Stale targets go.** Region: `dev/reclaim` (new), its timer.
- Daily, `cargo clean` in each clone under the agents' work directory whose branch is merged or whose PR is closed, or untouched for 7 days, and that no process is working in, printing what it freed. It never deletes a clone.
- Done when: a run frees the stale targets (the PR states how much) and leaves active clones alone.
- Built: `dev/reclaim` (a dry run by default; `--run` frees; `install` runs `--run` daily at 04:00 as `harness-reclaim.timer`). It also keeps a stale clone that changed in the last hour, since an agent between two commands has no process in its clone.

**5.4 Test brains on an incremental build.** Region: `dev/drive.mjs`, `Cargo.toml` profiles, the demos' build lines.
- Test brains run the scripted model on small databases and don't need release speed, but a release build can't build incrementally, so every core edit recompiles all its dependents optimised. Time `drive.mjs up` after a one-line change in `crates/brain` and in `crates/core`, and one scripted demo's run, release against the dev profile (`debug = "line-tables-only"`, dependencies optimised). Switch if dev is faster and the demos pass within their timeouts.
- Done when: the PR has the numbers and `drive.mjs` uses whichever won.

## Order

1.1 first and alone, since it touches every crate. Then four streams at once, each task merged before the next in its stream starts:

- Checks: 1.2, then 2.1, then 2.2, 2.3 and 2.4 side by side, then 2.5 (after 2.4) and 2.6, then 2.7.
- Deploy: 3.1 (on once 2.1 is in), 3.2, then 3.3 (after 4.1); 3.4 after 2.2; 3.5's design whenever a designer is free.
- Signals: 4.1, then 4.2 once 2.5 is in; 4.3 once 2.4 is in.
- Building less: 5.1, 5.2, 5.3 and 5.4 in any order.

What Max feels first: 1.2 (the cheap checks), 5.3 (his disk back), then 2.1 with 3.1 (checked off his machine, and merged means live).

## Not done, and why

- **No merge queue.** No escape in the record came from two PRs that broke each other. CI on main, `main-green` refusing merges onto a red main, revert-first, and deploying only green main contain that to a red main for one run, which never reaches Max, and a queue on the VM would put a full build per merge back on his machine. GitHub's own merge queue needs a repo owned by an organisation, and this one is owned by a user. Requiring branches up to date before merge would serialise merges at one CI run each (38 merged on 15 Dec). Revisit when an escape says so.
- **No token pool.** Builds on the VM are already few once CI builds, the store reuses its builds and every release build on the VM takes one lock. Max: extra reserve slows his builds "to no gain". Revisit if peak load in his hours (4.1's pressures, on 4.2's panel) says so.
- **Lints don't deny `expect`, `panic` or indexing.** An `expect` is the explained panic Max asked for, and 3.3's hook explains the rest with file, line and context; denying indexing would turn hundreds of `v[i]` into `.get().expect()` noise.
- **No tests below the scenarios** without Max's answer: the property check of the fold is [his question](plan.md#questions-only-max-can-answer).
- **The page isn't typed from the Rust model yet** (the boundary typed from one source). Most of the page's 88 baselined type errors (34 are properties that don't exist on a type) are properties of untyped values. Typing the rows the page reads from core's types (generated `.d.ts`) would turn that baseline into a real check of the seam where page breakage lives. 2.7 catches the protocol breaking across builds meanwhile. The next version after these, not designed here.
- **Agents act as Max.** Every build runs build scripts and proc macros able to read his keys and tokens, and agents that read untrusted content (issues, web pages, dependency source) push with his token. 2.1's branch protection applies to admins, which stops a slip but not an agent that means to: the same token turns protection off, so 2.1 only makes that a visible act (4.1 wakes the holder on an unannounced change). Closing it takes a scoped credential, [his question](plan.md#questions-only-max-can-answer).
- **The page's own security is the reviewer's and the smoke set's.** 127.0.0.1 and the `Origin` check are built and 2.6 shows them; what renders agents' content gets the `security` label (4.2) for Max's review after the merge.
- **`AGENTS.md` isn't shortened here.** Each task replaces the lines it names, and `names` checks that the paths and commands it names exist, not that they run. Shortening it is [a todo item](todo.md#docs-and-dev).
- **Core stays one crate.** Every core change rebuilds the workspace, and that's the price of the model living in one crate. Keep core free of heavy dependencies and build scripts; 5.1 removes the worst cost riding on it.
- **Real-model checks stay off CI.** Max's login would be a secret on a public repo's runners; the rehearsal's one real response stays on each machine, and the scripted model's rules (2.2) stand in for the API's contract.
- **No snapshot before a one-way deploy.** The log keeps every record, and going back skips what the older build can't read rather than destroying it; 3.1 deploys a one-way commit alone so that is all it skips.
- **`home` is deployed the same way, later.** It runs on Max's other machine; `dev/serve home PORT --follow` installs the follower there once it is proven on `work`.
