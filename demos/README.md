# Demos

What the harness does, as scenarios you can watch. Run one your change touches: `demos/NAME/run.sh`, unless its row gives another command. What it checks, its options and its needs are in that script's top comment, or in the `README.md` beside it.

- **Build.** A demo builds this clone, uncommitted work included, waiting for the machine's build lock. `HARNESS_BUILD=DIR` runs a stored build instead (`dev/build COMMIT` prints one's), except in `edge-keeper`, `fold-id`, `graph-upright`, `home`, `reboot` and `relaunch`, which choose their own.
- **Model.** The scripted one, or none, so it is free, unless the row says Sonnet, which is on Max's subscription. `MODEL=…` picks another in `brain`, `browser`, `browser-rows`, `cancel`, `edge-client`, `history` and `pages`.
- **Afterwards.** Many leave their test brain up, under the demo's name, until `node dev/drive.mjs down --brain NAME`. In a harness agent's call it ends with the call: to look at it after, run `node dev/drive.mjs up --hold --brain NAME` in the background.
- **As checks.** `dev/scenarios` runs those listed in `demos/scenarios`, as GitHub does on `main`; `dev/scenarios NAME` runs any that has a `run.sh`, or a script of its own name.

## Chats and agents

| Demo | What it shows | Time |
|---|---|---|
| scripted | the scripted model: a tool call, a fork, a streamed reply, a reply of only a thought | 25 s |
| brain | a chat, a fork and an engineer build a small repo, through a `kill -9` of the brain | 30 s |
| chat-turns | a chat ends its turn while its background work runs; an agent on its own can't | 40 s |
| wait | a chat takes each background result as it lands, and answers Max during a wait | 40 s |
| starts (`node demos/starts/starts.mjs`) | an agent starts in a clone made in the same response, and on its directory's `AGENTS.md` as it is now | 30 s |
| effort (`node demos/effort/effort.mjs`) | an agent reads its settings, changes its effort mid-turn, and leaves the one Max picked | 30 s |
| messages | agents tell each other things with `message` | 1 min |
| open-chat | an orchestrator opens a chat for Max, and hears when it is done or abandoned | 30 s |
| evidence (`node demos/evidence/evidence.mjs`) | a report that names a call brings that call's real output | 1 min |
| history | an advocate finds and quotes Max's words from another chat | 1 min, Sonnet |
| done-abandon | an agent marks its chat done, or abandons it, on Max's words only | 1 min |
| compaction (`node demos/compaction/compaction.mjs`) | a chat compacts twice in a turn, and what its new context opens with | 30 s |
| cap | every chat waits while the plan's usage is at Max's cap | 90 s |

## Tools and limbs

| Demo | What it shows | Time |
|---|---|---|
| open (`node demos/open/open.mjs`) | one `read` and one `write` for files, pages, chats, skills, calls and the web | 2 min |
| shell (`node demos/shell/shell.mjs`) | an orchestrator works on files with no `bash`, and starts an engineer that has it | 2 min |
| run (`demos/run/cut.sh`) | a `run` result too long for the context, and reading the rest of it | 10 s |
| run (`node demos/run/keep.mjs`) | values that last from one `run` to the next: through a failure, brain crashes, a fork, a compaction and a move back, and what is refused | 1 min |
| limbs-per-machine | three chats in three directories on one limb process, each agent in a systemd slice | 30 s |
| limb-swap | a limb moves onto a new build with a command running and a tab open | 1 min |
| browser | a chat hands an expense claim to a browser agent, and its tab to Max | 1 min, Sonnet |
| browser-rows (`demos/browser-rows/run.sh [RUNS]`) | a browser agent's chore in a list of rows that look alike, and what it cost | 1 min, Sonnet |
| browser-rows tools (`demos/browser-rows/tools.sh`) | each browser tool called directly and from a program | 1 min |
| browser-trusted | the browser's clicks and typing count as a person's (`isTrusted`) | 1 min |
| tab-close | a popup an agent's tab opens is the agent's, and stopping the tab is a plain success | 30 s |
| edge-client | agents ask for tabs in Max's and Kibra's Edge, through a stand-in keeper | 1 min, Sonnet |
| edge-keeper | the Edge keeper on Linux: two clients each see only their own profile's tabs | 20 s |
| edge-open-tab (`node demos/edge-open-tab/run.mjs`) | a tab in each of Max's real Edge profiles, through the keeper on his PC | 10 s |
| edge-front (`node demos/edge-front/front.mjs`) | whether `front` raises a tab in Max's real Edge | 20 s |
| edge-rehello (`node demos/edge-rehello/run.mjs`) | a client carries on when Kibra's real Edge profile is closed and reopened | 30 s |

## Stopping, restarting, deploying

| Demo | What it shows | Time |
|---|---|---|
| interrupt | Stop cuts a reply or a call at once, and the chat carries on from an edit or new words | 1 min |
| filter-stop | Anthropic's safety filter stops replies: a chat and its agents carry on, a chat stopped twice waits for Max, an agent ends saying why | 1 min |
| stuck | The provider rejects a chat's request: it waits for Max, saying why, with what it started still running, and goes on when he writes | 1 min |
| take-back | Max takes back words no request has read | 1 min |
| cancel | abandoning, Ctrl-C, a service restart, and what still runs after each | 3 min |
| relaunch | a deploy with no failed request, and broken builds refused or rolled back | 15 min, and five release builds the first time |
| build-reload | an open tab reloads onto a new build, with its card and half-typed words | 1 min |
| reboot | a `dev/serve` brain comes back after a boot and a crash | 30 s |
| breaks (`node demos/breaks/breaks.mjs`) | a tree of agents while its brain, limb, link, disk, clock, model and build fail at random, from a seed: nothing is lost, run twice or stuck | 1 min a seed |
| fold-id | a build with the same fold opens from the last one's seed; another folds every record | 10 min |
| seeds | writing a seed never stops the brain, and a disk in trouble loses no record | 3 min |
| unread | a brain keeps a later build's record it can't read | 10 s |
| signals | breakage reaches the harness's engineer, once per cause | 30 s |
| reclaim | `dev/reclaim` frees merged and untouched clones, and keeps those in use | 5 s |
| home | the `home` brain, as Max uses it | long-lived |
| deploy | the page as Max's phone reaches it, through a stand-in for Cloudflare Access | 30 s |

## The chat window

| Demo | What it shows | Time |
|---|---|---|
| composer | the entry box, the model and effort pill, its menus and hints | 30 s |
| loop-face | Stop, Interrupt, the microphone, Edit and the task menu, by touch | 3 min |
| stop-marks | what a Stop leaves in the log, and Edit's box | 1 min |
| blob-hover | what each click on a chat's blob will do, shown under the mouse | 2 min |
| dictate-again | dictation started again while the last one finishes | 30 s |
| dictation-head | dictation keeps its first words on a slow connection | 40 s |
| live-end | a chat keeps to its live end while its view shrinks | 2 min |
| earlier-scroll | flinging through earlier contexts, with no jump or gap | 10 min |
| one-scroll | the chat and its page as one scroll, measured each frame | 8 min |
| log-crash | an entry that can't be drawn costs only itself | 2 min |
| context-range | a chat's context read by entry range | 1 min |
| pages | a chat writes a page, presents it, changes it and presents it again | 1 min |
| page-headings | a page's headings and bold, in two themes | 1 min |
| page-bottom | a page stays below its chat's last entry, and still while Max reads it | 2 min |
| themes | every theme held to the design's bars, with pictures | 4 min |
| embedded-get | an agent's embedded images change nothing | 1 min |
| face-refuses | the face answers only its own page | 15 s |

## The map, and what the page costs

Those marked † read the `home` brain, which has to be running on this machine.

| Demo | What it shows | Time |
|---|---|---|
| graph | the map's shapes: joins, compactions, edits, forks, background calls | 40 s |
| graph-upright (`demos/graph-upright/pin.sh DIR`, then `run.sh`) | how a change to the map's layout looks and measures on a snapshot of the work brain | 20 min |
| map-heals (`node demos/map-heals/map-heals.mjs`) | the map comes right by itself when its layout worker fails | 3 min |
| map-smooth † | how smoothly the map pans and zooms | 3-6 min |
| fly-cost † | what a card's flight costs | 3-8 min |
| soak (`node demos/soak/soak.mjs [--quick]`, `--long`, `--tab`) | the page under a day's work, held to budgets | 13 min quick |
| page-hitches | what made a page hitch, read from the brain's log | 30 s |
| app-perf (`node demos/app-perf/measure.mjs`) † | where the time goes when Max opens the app and taps around | 2 min a profile |
| app-perf deltas (`node demos/app-perf/deltas.mjs`) † | a page patched by each update equals one opened fresh, a page's rows outlive its closing and a new build, and what the updates weigh | 5 min |
| app-perf blobs (`node demos/app-perf/blobs.mjs`) | what the blobs cost, and that they look the same | 2 min |
| app-perf pips (`node demos/app-perf/pips.mjs`) | a blob's compaction dots stay on its outline | 1 min |

## The outside world

| Demo | What it shows | Time |
|---|---|---|
| github-reading (`demos/github-reading.sh`) | code reading GitHub's pull requests, with no agent | 3 min |
| outside-fold (`demos/outside-fold.sh`) | what is known of an outside thing, and when it is stale | 2 min |
| import-words-stores (`demos/import-words-stores.sh`) | Max's words from every transcript store, in one record | 1 min |
| words-only-his (`demos/words-only-his.sh`) | which sends in the stores are Max's own | 2 min |
