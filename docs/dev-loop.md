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
| Inner loop | the agent's clone, inside `harness.slice` | `dev/check` on what the branch changes; `cargo clippy -p` rather than `check`, so there is one set of artifacts; the page served from disk | format, lints, the page's names and types, shell errors, machine names, broken doc paths; reports checks weakened | under a minute warm; seconds for a JS change | No ([V1](#v1-cheap-checks-before-review)). Today: fmt and clippy at the agent's choice of scope |
| PR | GitHub's runners, on the PR merged with main | `dev/check --all --scenarios`: everything above for the whole workspace, dependency policy, one release build kept by commit, the smoke scenarios, the corpus of old state folded | the above, plus behaviour the scenarios cover, a control without a name, a page error, a panic, a process left behind, state older builds wrote that this one can't fold | about 15 min, none of it on Max's VM | No ([V2](#v2-every-pr-checked-off-maxs-machine)) |
| Review | the `reviewer` role, an agent that didn't build it | the PR's checks for its head commit, the diff, the weakened report; CI's build, fetched, not rebuilt; each new demo fails on main's build and passes on the PR's | intent, design, vacuous demos, what tools can't see | agent minutes, no builds | The review exists; the checks it reads, the role and the build store don't |
| Merge | GitHub | a merge commit, which branch protection allows only with `check` and `review` green on the head commit | a verdict or check for a different commit | seconds | No (V2) |
| Main | GitHub's runners, each push to main; nightly | the same command; nightly, every scripted demo | two merged PRs that break each other; demos outside the smoke set | about 15 min; nightly off the VM | No (V2) |
| Deploy | each long-lived brain's own machine | a follower takes green main's stored build: preflight, rehearsal on a copy of this machine's state (opening every live chat), switch in a pause, going back on failure | this machine's state and environment; a build that can't start or dies | the rehearsal and takeover; no build on the VM | Relaunch, rehearsal and going back within the 3-minute watch are built (`crates/limb-builds`); the rest is [V3](#v3-merged-means-live) |
| Live | `dev/signals`, read by `dev/uptime-probe` | per build, from the journal: page errors by signature, panics, restarts, error lines; processes, defunct children, memory, open files, disk | what only time and real use show | near free | The face, dictation and tunnel are probed; signals are [V4](#v4-breakage-reaches-an-agent-before-max) |
| Learn | each PR that fixes an escape | its Escape section: the cheapest check that would have caught it, and that check | the loop's own gaps | a paragraph | No (V4) |

## What "cheap checks" means here

Linting is one case of a general one: everything the harness reads at run time, and every name that crosses a file or a language, has a reader that can run ahead of time, and the loop runs each reader at the earliest stage that can see the defect.

- Rust: the compiler and clippy, with the lints kept in the repo and the toolchain pinned.
- The page's JavaScript: name, import and type resolution (`deno check`) and lint (`deno lint`), with no build step added to what ships.
- Shell (`dev/`, demos): shellcheck.
- Names across files: skills and tool sets in roles (the brain's own loader, refusing what it would otherwise skip), repo paths and links in docs, demo rows in `demos/README.md` against demo directories.
- Persisted state: the new build's fold, run on state that older builds wrote, and the older build's fold on what the new one writes.
- The running page and brain, in every demo: no reported page error, no panic, every control named for assistive technology, no process left behind.
- Dependencies: advisories, banned and unused crates (`cargo deny`, `cargo machete`), and `--locked` builds.
- The diff itself: machine names, home paths and `/tmp` in source (the environment is read only at the edges), and a report of every check it weakens.

## What shapes it

1. **Each check runs at the cheapest stage that can see its defect.** Locally, only what the branch affects; on GitHub, everything, again.
2. **One command, `dev/check`, at every stage.** CI only installs the tools and calls it, so no check runs in one place only.
3. **A commit is the unit of evidence.** Each check result, build and deploy is keyed by commit, made by a machine, made once, and reused downstream: GitHub's checks for results, `~/.local/share/agent-harness/builds/COMMIT/` for builds. Nobody reports "clippy passed" in words, and nobody rebuilds what CI built.
4. **The checks every run should make live in the one driver**, `dev/drive.mjs`, so each of the hundred demos makes them without writing them.
5. **The heavy stages run off Max's machine.** CI runs on GitHub's runners, free because the repo is public. His VM keeps the inner loop and each brain's deploy rehearsal, which needs that machine's state.
6. **Weakening a check is visible, and waits on no one.** `dev/check` reports it, the PR says why, and CI labels it for Max's review after the merge. Harness PRs never wait on him.
7. **Deploy follows green main on every long-lived brain.** Nobody decides it ("Merged but not deployed is wasted time", Max, 14 Dec): batches come from merges that land during a relaunch, and the switch waits for a pause in his use.
8. **The machine stays shared by the operating system, with a small reserve.** Windows keeps 2 CPUs; `harness.slice` keeps its weights, IO weight, memory ceiling and its quota of the CPUs less one (built: `yield_to_the_harness`, `dev/host-io`). Max: "small reserve not large at each level". The loop gets cheaper by doing less, not by reserving more.
9. **Every escape is asked for the cheapest check that would have caught it**, in the PR that fixes it.

## Versions

Each version is something Max feels. Each task fits one engineer's context, names its region, and ends in a check that says it's done.

### V1: Cheap checks before review

Max feels: the kind of #360 (an unknown name on his page for two weeks) and #392 (his machine's name in a cert check) stops reaching him, and reviews stop spending turns on what a tool can say.

It removes: review findings at lint level, the question of which clippy an author ran, and the inner-loop escapes above.

**1.1 Toolchain and lints in the repo.** Region: `rust-toolchain.toml` (new), `Cargo.toml`, `crates/*/Cargo.toml`, `clippy.toml` (new), and the code the lints flag.
- Pin `rust-toolchain.toml` to the current stable release (components clippy and rustfmt, target `wasm32-unknown-unknown`). From Rust 1.90 that also links with lld on x86_64 Linux, which shortens every relink of the big binaries. If the newer clippy flags more than fits this task, pin 1.88 here and bump in a follow-up.
- `[workspace.lints]` denies clippy's `unwrap_used`, `dbg_macro`, `todo` and `unimplemented`, and every crate takes `[lints] workspace = true`. Max, 14 Dec: "a poorly explained panic, that's not okay. The code needs to be exemplary": an `expect` says why it can't fail. The limb crates keep their stricter denies. `clippy.toml` allows unwrap in tests. There are 107 `.unwrap()` today.
- `--locked` on every cargo command under `dev/`, `demos/` and `crates/limb-builds`.
- Done when: `cargo clippy --locked --workspace --all-targets -- -D warnings`, and clippy of `harness-face-tab` for wasm32, pass on the pinned toolchain; `cargo fmt --all --check` passes; an `.unwrap()` added anywhere fails clippy. It lands first and alone, since it touches every crate.

**1.2 `dev/check`.** Region: `dev/check` (new), `deno.json` (new), `dev/check.baseline` (new), `AGENTS.md` (How the work runs), `roles/engineer.md`.
- A node script with no packages. `dev/check` checks what the branch changes against its merge base with `origin/main`, plus uncommitted changes. `--all` checks everything (what CI runs). `--scenarios` adds V2's steps. `--update-baselines` rewrites the baseline when it has gone down.
- Steps, each named and timed, the independent ones concurrently:
  - `rust-fmt`: `cargo fmt --all --check`.
  - `rust-lint`: clippy with `-D warnings` on the changed crates and their reverse dependencies (from `cargo metadata`), or the whole workspace when `Cargo.toml`, `Cargo.lock` or the toolchain changed; `harness-face-tab` for wasm32 too when affected.
  - `js-lint`: `deno lint`, with `deno.json` covering `crates/face-web/src/page`, `dev` and `demos`, and excluding the vendored marked, DOMPurify and highlight.js.
  - `js-types`: `deno check` with `checkJs` and the DOM library. Zero allowed of unknown names, missing exports and unresolved modules (TS2304, TS2552, TS2305, TS2614, TS2307). The rest (158 today, mostly properties of untyped values) are counted by file and code against `dev/check.baseline`, and a count may only go down.
  - `shell`: `shellcheck -S error` on the shell scripts in `dev/` and `demos/`.
  - `literals`: machine names, `/home/` paths, user names and `/tmp` in `crates/`, `dev/` and `roles/`. Its exceptions are a list in the script.
  - `names`: every relative link, and every repo path in backticks, in `AGENTS.md`, `docs/*.md` and `roles/*.md` resolves; each row of `demos/README.md` names a demo directory, and each demo directory has a row.
- Two reports that never fail. `weakened` lists what the diff adds of: lint `allow`/`expect` attributes, `deno-lint-ignore`, `@ts-ignore`/`@ts-expect-error`/`@ts-nocheck`, baseline growth, literal exceptions, deleted demos or demo lines, and `|| true` in demos. `size` counts changed lines without `Cargo.lock` and vendored files, and over 800 asks the PR to split or say why.
- A missing tool fails the check with its install line (`nix profile install nixpkgs#deno nixpkgs#shellcheck`). A step that skips silently is the failure of #341.
- Each run appends a line to `~/.local/state/agent-harness/checks.jsonl`: commit, dirty or not, arguments, and each step's result and seconds.
- Fix today's 9 `deno lint` problems; the 158 type errors go into the baseline.
- In `AGENTS.md`, "Checks are `cargo fmt` and `cargo clippy`, nothing more" becomes: `dev/check` is the gate, an engineer runs it before handing off and hands over a commit, not a claim, and engineers still write no tests. `roles/engineer.md` names it.
- Done when: on main, `dev/check --all` passes warm in under a minute (the PR states the number), and `dev/check` on a one-file JS change takes seconds. Each of these, seeded on a branch, fails it, naming the file and line: `st` undefined in `log.js` (#360); an import of a name a module doesn't export; `mx-hv-mj.local` in a crate (#392); a broken doc link; a demo directory without a README row; a shell syntax error in `dev/`. An added `#[allow(clippy::unwrap_used)]` shows under `weakened`.

### V2: Every PR checked off Max's machine

Max feels: the full check, a release build and the scenarios run on every PR on GitHub's machines, not his VM. A regression like #374's fails on its PR, before merge, and every PR he reads shows its result and its reviewer's verdict.

It removes: the reviewer's and merger's release builds, merge-time workspace builds on the VM, verdicts that live only in chats, and demos that rot unrun.

**2.1 CI runs `dev/check`.** Region: `.github/workflows/` (new), `dev/check` (the deps step), the repo's branch protection.
- Runs on pull requests and on pushes to main; a newer push to a PR cancels its older run. It installs the pinned toolchain, deno (pinned), shellcheck, and `cargo-deny` and `cargo-machete` as prebuilt binaries, with a cargo cache keyed on `Cargo.lock`, then runs only `dev/check --all`. `--all` gains the `deps` step: `cargo deny check advisories bans sources` and `cargo machete`.
- Unless the change is docs only, it builds the release once (`cargo build --locked --release --workspace --bins --example act`, the command relaunch uses, so features never differ) and uploads the binaries and roles as an artifact named by the commit.
- Branch protection on main requires the `check` context on the head commit; an admin can still merge past it when GitHub is down, saying why in the PR.
- Done when: a PR shows the check; a PR seeded with one of 1.2's defects goes red, naming it; `cargo deny` runs; the run's time is in its summary; the artifact downloads and its `harness-brain --version` names the commit.

**2.2 What every demo checks.** Region: `dev/drive.mjs`, the test brains' shutdown, and the demos this surfaces.
- A run of `drive.mjs` fails, printing the evidence, on: a page error the brain logged (the page reports handled errors there; today `drive.mjs` fails only on uncaught ones, which is why #360's 32 errors were read by no one); a panic or error line in a test brain's log; an interactive element without an accessible name (CDP's accessibility tree); a process of a test brain left behind, or defunct, at `down`.
- Run every scripted demo once; fix what surfaces, or add a line to `docs/todo.md`. If it is a lot, return it as a second task.
- Done when: reverting #383's fix, or #360's, makes an existing demo fail.

**2.3 The loaders refuse, and a check needs no model.** Region: `crates/brain` (role and skill loading, `gate.rs`).
- Loading roles and skills refuses an unknown tool set, skill or role name, naming the file and line. A skill missing on this machine is a loud line in `/view` and at the agent's start, never a silent skip (#341).
- `harness-brain --check` takes which pathways to run, so a check can fold, decide and serve a database with no model call.
- Done when: a misspelt skill name fails `--check`, naming it; `--check` with fold, decide and serve runs with the network off.

**2.4 Scenarios in CI, nightly, and the corpus of old state.** Region: `dev/check` (the scenarios and corpus steps), `demos/scenarios` (new), the workflows. After 2.1, 2.2 and 2.3.
- `dev/check --scenarios` runs each demo listed in `demos/scenarios` on the scripted model, on the commit's build, each with its timeout. The list is a smoke set of about six, from the controls Max uses most (chat, stop, interrupt, dictation, the composer) and the escapes above; a demo is listed only once it has been seen to fail with its feature broken (#354 found demos that pass anyway). The app-perf budgets stay off: shared runners make them noisy.
- Nightly on main, CI runs every scripted demo. Results go by commit; a demo that fails and then passes on the same commit is flaky, marked `quarantined DATE` in the list with a line in `docs/todo.md`, and still runs without failing the check.
- The nightly run keeps its test brains' databases as the corpus of old state, as an artifact. Each PR's check folds the latest corpus with its own build (`--check`: fold, decide, serve), and main's build folds the databases the PR's scenarios wrote. A new build that can't fold old state fails; an old build that can't fold the new state is a one-way change, which is allowed and labelled `state-format` for Max's review after the merge.
- The job gives the harness what it needs on an Ubuntu runner: a systemd user manager (`loginctl enable-linger`) and Chromium for `drive.mjs`. If the harness can't run there, that is a finding about its portability: return it.
- Done when: the smoke set passes on a runner; a branch removing the Stop button's `aria-label` fails its PR; a fold rule made stricter on a branch fails its PR on the corpus (#322's kind); the PR states CI's wall time.

**2.5 The reviewer role.** Region: `roles/reviewer.md` (new), `AGENTS.md` (the review lines), branch protection. After 2.1 and 5.3.
- The reviewer is given the task statement and the diff, not the author's reasoning. It waits for the PR's checks (`gh pr checks --watch`) and reads them, never the author's report. It runs CI's build of the PR from the store (`dev/build`), never building it. Each new or changed demo must fail on main's build and pass on the PR's. It requires the PR to justify each `weakened` line, and asks what the author checked by hand and where that is now (a scenario, or the reason it isn't). It hunts for what is missing, weakened, or will break on relaunch or in the page, and for docs and models left stale (a finding reviews keep making).
- Its verdict goes on the PR as a comment, and as a `review` status on the head commit, which branch protection then requires. A push after the review needs a new one.
- Done when: a PR merges only with `check` and `review` green on its head, and a review of a seeded PR with a demo that passes on main's build sends it back.

### V3: Merged means live

Max feels: a fix reaches his page minutes after it merges, with nobody asking. The switch never comes while he's dictating, and a build that crash-loops is gone from without him, its panic explained.

It removes: the agent turn spent deploying, the "is another chat relaunching?" check, merged-but-undeployed time, the VM's deploy builds, and environment refusals counted as bad builds.

**3.1 Follow main.** Region: `dev/serve`, `dev/follow` (new), `AGENTS.md` (Deploys are batched). Can be built at once; turn it on only once 2.1 is in.
- `dev/serve NAME PORT --follow` adds a user timer, every 2 minutes, running `dev/follow NAME PORT`. When the newest main commit whose checks passed isn't in the running build (`/view`'s source) and no relaunch is in flight, it relaunches onto it, taking its build from the store (5.3) when there is one. One runs at a time, merges during a relaunch go in the next one, and a commit marked bad (3.3) is skipped.
- Each deploy appends a line to `~/.local/state/agent-harness/NAME/deploys.jsonl`: the commit, the PRs it brings, each stage's start and end, the outcome and its reason. Agents read it, and the dashboard shows merge-to-live time from it.
- In `AGENTS.md`, "Deploys are batched" and its journal check become "deploys follow main", with where to read them.
- Done when: a merge to main moves the work brain onto it within one tick plus the relaunch, with no agent acting; two merges a minute apart make one relaunch; the deploy log has every stage with its times.

**3.2 Switch in a pause, and hold rather than refuse.** Region: `crates/limb-builds` (relaunch), `crates/brain` (Max's last input), the page's relaunch stage.
- The rehearsal starts at once. The takeover waits until Max has made no input for 2 minutes (no page input, no dictation, no message), and the page shows the new build ready and waiting. `now` skips the wait, for going back and for agents testing relaunch.
- A preflight runs first: the headless shell is present, the disk has room, the provider answers a token count. What fails there holds the relaunch with its fix named, rather than refusing the build. A refusal after it says which kind it is: the build is bad (its gate on the copy failed, the page threw, the readback differs), or this machine can't check now. `dev/follow` retries the second kind every 30 minutes and wakes a chat once per cause.
- Done when: a relaunch while dictation is recording waits, then switches after the pause; with the headless shell moved away, a relaunch holds before rehearsing, naming the install command.

**3.3 Go back from a crash loop, and explain the panic.** Region: `dev/serve` (its units), `crates/limb-builds`, `crates/brain` (a panic hook), `Cargo.toml` (`[profile.release] debug = "line-tables-only"`).
- Three restarts of one build within 10 minutes start the build before it (staged builds are kept), never twice in a row; mark the crashing commit bad (`builds/COMMIT/bad`, with the panic) so the follower skips it until main moves past it; and wake a chat with the panic and the build.
- A panic hook logs the build, the file and line, a backtrace, and what the brain was handling.
- When the brain is down, the way back by hand is one command, in `AGENTS.md`.
- Done when: a test brain whose build panics 20 s after opening is back on the build before it with nobody acting, the follower doesn't move it forward again, and the woken chat has the panic with its file, line and what it was handling.

**3.4 The rehearsal opens every live chat.** Region: `crates/limb-builds` (the rehearsal's page load). After 2.2.
- The rehearsal's headless page opens each live chat of the copy and applies 2.2's checks (page errors, accessible names), refusing the build on what fails.
- Done when: a rehearsal of a build carrying #360's bug refuses it.

**3.5 The takeover folds only the tail.** Region: `crates/brain`, `crates/substrate`, `crates/limb-builds`. Design first: hand it to a designer, with the "How to design this" section in its brief.
- The candidate re-folds all of the live database while the old build serves read-only: 51 s typical, 389 s once, on 16 Dec, which starved the disk and dropped Max's dictation. With a deploy on every merge, that window is the disruption that's left. The candidate could continue from the rehearsal's fold and fold only the records written since, which meets the seeds item in [`todo.md`](todo.md#substrate-s1).
- Done when: the takeover's read-only window is seconds on the work brain, and its state is checked equal to a full fold, as `--refold` checks a seed.

### V4: Breakage reaches an agent before Max

Max feels: he stops being the one who notices. A page error, a panic or a leak on a live brain wakes an agent within minutes, with the message and the build.

It removes: #360's 14 days of page errors in a journal nobody read, #371's leak found by hand, #400's script failing for hours, and a full disk found mid-deploy.

**4.1 Signals by build.** Region: `dev/signals` (new), `dev/uptime-probe`.
- `dev/signals NAME` reads, from the brain's journal since its build opened (the build is the log's first line): page errors grouped by signature, panics, restarts, and error lines per unit; and from `/proc`: processes, defunct children, memory and open files; and the disk's use. It prints this build against the one before. It needs no running brain, so it works in a crash loop; it is how an agent reads the live brain's health.
- At its 5-minute press, `dev/uptime-probe` runs it and wakes a chat, as it already does after three failed probes, on a page error or panic signature new to this build, more than 5 defunct children, disk over 85%, or a command of its own writing to stderr.
- Done when: a page error seeded in a test brain's page wakes the chat within 5 minutes with the message and build, once per signature.

**4.2 Learn from escapes.** Region: `AGENTS.md`, `dev/dashboard`, the workflow.
- A PR that fixes something which got past the loop gets the label `escape` and an Escape section: the PR that caused it, how long it lived, who noticed (Max, an agent or a check), the cheapest check that would have caught it and at which stage, and the check it adds, or why none. A review finding seen twice becomes a check the same way.
- CI labels PRs for Max's review after the merge (nothing waits for it): `weakens-checks`, `new-dependency` (new crates in `Cargo.lock`), `deploy-machinery` (`crates/limb-builds`, `dev/serve`, `dev/follow`), and `state-format` (from 2.4).
- The dashboard gets a loop panel: escapes in the last 30 days by who noticed (Max's share should fall), CI time at p50 and p90 with its re-runs, merge-to-live time, `dev/check` time at p50 and p90 from `checks.jsonl`, and Max's review list. A check that hasn't failed in 3 months and costs over 30 s is a candidate to move later or remove.
- Done when: the panel shows the escapes above (their PRs labelled), last week's numbers and the review list.

### V5: Builds do less

Max feels: his VM is busy less often, his disk comes back, and engineers turn around faster.

It removes: a release LTO wasm build on every core edit in every profile and clone, a brain recompile on every `git add`, near-cold demo builds, per-brain source clones, and 75 GB of stale targets.

**5.1 The tab is built once per content.** Region: `crates/face-web/build.rs`.
- Every change under `face-tab`, `core` or `substrate` re-runs a nested release build of the tab with LTO and one codegen unit, separately for check, clippy, debug and release, in each clone. Key the built wasm by a hash of its inputs (those sources, `Cargo.lock`, the toolchain, and whether the outer build is release) in a machine-wide cache (`~/.cache/agent-harness/tab/`), built under a lock in one shared target directory, with LTO and one codegen unit only for a release outer build. Under clippy, which runs nothing, an empty placeholder will do; the top comment says so.
- Done when: with times before and after in the PR, a clippy after a core edit that another clone has already built builds no wasm, `drive.mjs up` serves a working page, and a release build's tab is unchanged.

**5.2 A commit doesn't recompile the brain.** Region: `crates/brain/build.rs` and what reads `HARNESS_SOURCE`.
- The build id re-runs `brain/build.rs` on every change to git's HEAD or index, which recompiles the brain crate. Keep the id exact, `+dirty` included, since agents read it to know whether a brain runs their uncommitted change, while recompiling no library: for example the id in a tiny package only the binary uses, or written beside the build by `install`.
- Done when: after a `git add` of an unrelated file, `cargo build -p harness-brain` relinks without compiling the brain library, and `harness-brain --version` is still right.

**5.3 The build store.** Region: `dev/build` (new), `crates/limb-builds` (`install`, relaunch's build, pruning), `dev/drive.mjs`, `dev/serve`, the demos that make scratch clones (handover, flags, relaunch, deploy, words-old-record).
- `dev/build COMMIT` (or `--pr N`) puts a build in `builds/COMMIT/`: CI's artifact when there is one; otherwise it builds in one machine-wide builder clone (`~/.local/share/agent-harness/source`, replacing each brain's `NAME/source`) under a `flock`, so two release builds on the VM take turns rather than split the CPUs and memory.
- `drive.mjs` takes `--build DIR`. The demos that made a scratch clone take builds from the store, and their scratch target directories go. Relaunch takes a stored build when there is one, and keeps building locally as the fallback, so a deploy never depends on GitHub.
- Pruning keeps what a brain runs or links to, the newest few main builds, and anything under a day old.
- Done when: the handover demo's second run builds nothing; a relaunch of the work brain onto a main commit runs no cargo build on the VM; two release builds started together run one after the other.

**5.4 Stale targets go.** Region: `dev/reclaim` (new), its timer.
- Daily, `cargo clean` in each clone under the agents' work directory whose branch is merged or whose PR is closed, or untouched for 7 days, and that no process is working in, printing what it freed. It never deletes a clone.
- Done when: a run frees the stale targets (the PR states how much) and leaves active clones alone.

**5.5 Test brains on an incremental build.** Region: `dev/drive.mjs`, `Cargo.toml` profiles, the demos' build lines.
- Test brains run the scripted model on small databases and don't need release speed, but a release build can't build incrementally, so every core edit recompiles all its dependents optimised. Time `drive.mjs up` after a one-line change in `crates/brain` and in `crates/core`, and one scripted demo's run, release against the dev profile (`debug = "line-tables-only"`, dependencies optimised). Switch if dev is faster and the demos pass within their timeouts.
- Done when: the PR has the numbers and `drive.mjs` uses whichever won.

## Order

1.1 first and alone, since it touches every crate. Then four streams at once, each task merged before the next in its stream starts:

- Checks: 1.2, then 2.1, then 2.2 and 2.3 side by side, then 2.4, then 2.5 (after 5.3 too).
- Deploy: 3.1 (on once 2.1 is in), 3.2, 3.3; 3.4 after 2.2; 3.5's design whenever a designer is free.
- Signals: 4.1, then 4.2 once 2.1 is in.
- Building less: 5.1, 5.2, 5.4 and 5.5 in any order; 5.3 once 2.1 is in.

What Max feels first: 1.2 (the cheap checks), 5.4 (his disk back), then 2.1 with 3.1 (checked off his machine, and merged means live).

## Not done, and why

- **No merge queue.** No escape in the record came from two PRs that broke each other. CI on main and deploying only green main contain that to a red main for one run, which never reaches Max, and a queue on the VM would put a full build per merge back on his machine. GitHub's own merge queue needs an organisation's repo. Revisit when an escape says so.
- **No token pool.** Builds on the VM are already few once CI builds and the store reuses its builds, and the builder's `flock` covers the rest. Max: extra reserve slows his builds "to no gain". Revisit if peak load in his hours (4.2's numbers) says so.
- **Lints don't deny `expect`, `panic` or indexing.** An `expect` is the explained panic Max asked for, and 3.3's hook explains the rest with file, line and context; denying indexing would turn hundreds of `v[i]` into `.get().expect()` noise.
- **No tests below the scenarios** without Max's answer: the property check of the fold is [his question](plan.md#questions-only-max-can-answer).
- **The page isn't typed from the Rust model yet.** Most of the 158 type errors (54 are properties that don't exist on a type) are properties of untyped values. Typing the rows the page reads from core's types (generated `.d.ts`) would turn that baseline into a real check of the seam where page breakage lives. The next version after these, not designed here.
- **Agents still build as Max.** Every build runs build scripts and proc macros able to read his keys and tokens. That is [his question](plan.md#questions-only-max-can-answer).
- **Core stays one crate.** Every core change rebuilds the workspace, and that's the price of the model living in one crate. Keep core free of heavy dependencies and build scripts; 5.1 removes the worst cost riding on it.
- **Real-model checks stay off CI.** Max's login would be a secret on a public repo's runners; the rehearsal's one real response stays on each machine.
- **`home` is deployed the same way, later.** It runs on Max's other machine; `dev/serve home PORT --follow` installs the follower there once it is proven on `work`.
