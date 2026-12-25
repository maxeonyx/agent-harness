# Fast page

The plan for making what the page costs follow what is on Max's screen, or what just changed. On 17 Dec 2026 his tab used 400-700 MB, kept a core busy and locked up his laptop. Read this before changing what the page, the face or the link costs. It holds what is left and the budgets: delete each part as it lands, since what is built is described in the code's docs.

## The goal

- Idle, the page wakes for nothing it doesn't show.
- Its memory stays flat for days.
- No task runs over 50 ms on the phone profile (Chrome's 4× CPU throttle).
- A spawn joins the map within a frame, and nothing unrelated moves.
- A reload draws at once, and opening a chat costs a screenful.
- Every cost scales with what is on screen or what changed, at ten times today's work and a hundred times today's longest chat.

## The rules

What each change to the page, the face or the link keeps to. How each is built is in the code: the link and `Focus` in `crates/face-web/src/link.rs` and core's `attention.rs`, a context by range in `range.rs` and `bound.rs`, a tab's reload onto a new build in `page/tab.js`, the map's stages in `page/map.js`, its layout in `page/layout.js`.

- **Change** is the substrate's `Step` of rows, brain to tab, and each changed key feeds the one place that draws it.
- **Demand** is `attention::Focus`, stated on the link and never stored. The face cuts each link's rows, detail and live progress to it.
- **One owner for each part of the map's state.** What a node is, and whether it is folded: the brain. What Max opened: the page's `Focus`. Where a node sits: the layout, a function of the rows it is given. Hover, selection and the viewport: the view. Effects draw and decide nothing.
- **Position.** Whatever is resumed later (a row by its digest, a context by an entry, a stream by its identity and byte offset) has an answer for a position that no longer exists.
- **Time.** No view reads the clock. What flips with time alone ships as the instant it flips, and the page's one clock (`clock.js`) wakes once, at the earliest of those in view. Nothing aggregates "latest anything".
- **Builds that differ.** Each new thing the link carries is offered through `/wiring`'s `can`, so tabs and brains of neighbouring builds go on talking.
- **Load past the budgets** never sheds input, the queue, Max's drafts or the words he is reading. The blobs' animation, glides, and detail outside the viewport go first.

## Not to try again

- For the layout: warm-starting a global solver, or a fast one with a stability penalty (an append costs the whole project, and the picture depends on when a device opened it); re-optimising a local window kept in the store; laying out in the brain, which can't measure the browser's text and is the uptime process; never moving a node, time as the y axis, and force-directed, which degrade without bound, change the look Max tuned, or cost work every tick. Layout in the tab's wasm stays possible, at the price of the edit-and-reload loop his look tuning runs on.
- For an append's lines: moving those that only slide as a group with a transform. It saves at most a fifth of a heavy append's drawing, and Chromium draws them slower.
- For the marks: spinning them by CSS animation on the compositor, which costs Chromium as much CPU as drawing 13 frames a second. The canvas's size isn't a cost either: the frame rate is.
- For the log: a component for each entry, which never changes, so reactivity would be paid for and unused.

## Checks

One demo, `demos/soak` (T14), runs two ways, split by what they measure. Max, 29 Apr: cheap tests in the inner loop, expensive ones in the outer.

- **Quick, on main after a push, minutes.** A short scripted run at today's shape (building ten times it takes today's brain tens of minutes at one core, since each fold derives every row, so quick moves to 10× once V6 limits derivation), asserting the budgets that are counts: bytes, wakeups, layouts per change, DOM writes per update, blocks recomposed and nodes moved per append, rows equal to a fresh tab's, text resent, ranges joining up. Counts don't depend on how fast or loaded the machine is, so the run doesn't flake, needs no phone profile, and can be capped hard: CI runs it on main, and by hand it runs in `harness-soak.slice` (inside `harness.slice`) at one core (`CPUQuota=100%`) and idle IO, like the long run, with its browser in the same slice (Chromium has no session bus there, over which it would move itself out to `app.slice`). The cap costs only wall time. A breach fails the verdict.
- **Long, by hand, about an hour.** A day in one document, compressed: a hundred cycles of the same work (agents replying, cards opened and scrolled, a chat started and abandoned, the tab hidden and shown, the link cut), so whatever grows from one to the next is what a day of use leaves. It holds the page's memory, nodes and listeners, and the brain's memory, to a limit a cycle, and reports the times. It runs capped like the quick one. A breach is a todo item.

Beside the soak's, the deploy rehearsal holds one count budget on each machine's own database: each address its page opens (`look` in `crates/limb-machine/src/relaunch.rs`) holds at most 30,000 DOM nodes, so a page that draws far more than it shows on Max's biggest projects is refused before it deploys, on any machine's load. A breach refuses the build.

## Versions

Each version is a moment in Max's day, with what is left of it, by the task that found it. Left to do as tasks of their own: T9's list, then T17 and T16.

### V1, a tab left open costs nothing

- **T1, the pinned look.** The snapshot (17 Dec, 2.1 GB) and the pin (`afe4613`) are in `~/agent-harness-work/pin-look` on mc-wsl-fd, private and outside every repo, `pin` naming the pin. A look change runs `demos/graph-upright/pin.sh` with that directory in its clone, naming only the areas and sizes it touches; `compare.sh` then says first whether its build made the same map of the snapshot, then which pictures differ from the pin's by more than its tolerance, set beside them. The pin is the map's final state, unfolded, and its whole areas as the page folds them at the snapshot's time. The directory is deleted (safe-rm) by whoever finishes the later of T9 and T12.
- **T2, nothing in view moves, so nothing runs.** Left:
  - The face stamps its clock on each link frame, offered through `/wiring`, which gives the page's clock its offset and the health sample its brain-to-pixels and stream lags (it has arrival-to-drawing only). Until then a hold flips on the device's clock.
  - A tab that locks up sends no health sample until it recovers, so a lockup that never ends shows only as samples missing, which nothing watches for.
  - An open card with a streaming agent cost the page's thread 130-213 ms a second, untraced; and `demos/app-perf/blobs.mjs` has not finished a run in its final form, so its desktop limit of 12 frames a second is untested.

### V2, a tab is sent only what it shows

- **T4, the card's fields go only to the card, and no row reads the clock.** Left:
  - `/outside` still reads the clock for staleness (an endpoint, not a row).
  - Which hold wins (sign-in, the limit, the cap) is written twice, in core's `State::hold` and the page's `holdOf`, with nothing keeping them in step, and nothing checks a hold flipping on the page's clock with the brain silent.
- **T5, a tab is sent what it shows** (`crates/face-web/src/link.rs`). Left:
  - A catch-up Step isn't split: its longest task ran 13 to 55 ms on a loaded VM. Frames are applied on the page's thread; if that misses its budget, the link and the Mirror move to a worker.
  - The soak asserts no line for the `Focus` deadline (behind from 1 s, relinked by 5 s).
  - A first open on a weak link is slow. At 1 Mbit/s and 150 ms, on the phone profile with work's rows of 25 Dec and files compressed as Cloudflare does, a chat opened by its link shows its words in about 15 s and the map comes in 15 to 22; at 250 kbit/s, 40 s and 44. (A return on the same build draws from what the device kept, the map in 3 s; one onto a new build fetches the scripts again: 6 s for the chat, 10 for the map.) Of the 15 s: 635 kB of files take 7 (the tab's wasm 293 kB, the scripts 215, unminified and in 36 files, the fonts 83); the link is dialled only once the wasm is in, so for over 1 s nothing comes; 381 kB of rows take 3; the rest is the phone taking them in. Dialling while the wasm comes would save about 1 s, and sending `mandate` and `head` only for an open card (the map reads `head` for "not started" alone) 79 kB of the rows, 0.6 s, or 2.5 at 250 kbit/s. The rows grow with a day's work, not with history, since finished work folds.
  - An opened card's sheet, Stop's cuts and settled calls fill in a round trip after it opens, seconds on a loaded brain, since they come in the `detail:` row once the card's `Focus` reaches the face. Sending the detail of the tasks his pointer is near, or the card asking `/detail/<task>` as it opens, would close it.
  - Opening a card on a task whose sheet Max hasn't seen may land at the live end rather than the sheet, since the landing (`land`, `stick` in `log.js`) runs before the `detail:` row says the sheet is there (unconfirmed).
- **T13, hiding writes nothing.** Left:
  - Two tabs on one device keep into one store, so the map drawn before the brain's answer may show the other tab's rows.
  - Nothing asserts that a reload draws at once against a time: the soak reports `reload-first-node`.
- **T15, faults on the link** (`demos/soak/faults.mjs`). Left:
  - Nothing checks that words or a Stop sent across a cut or a sleep arrive exactly once. Each fault runs once and alone.
  - The comparison is of what crossed the link, not the page's own Mirror, so a page that misapplies a frame it received isn't caught. Run after the faults, the reload stage found the page's own rows about ten Steps behind what the proxy had delivered, five times in five, with no relink. Not found whether the page drops frames it received (`apply` in `tab.js` discards a batch whose link closed before its animation frame) or the proxy counts frames it never delivered; the reload stage runs before the faults, so this is unasserted.

### V3, an update costs what it changed

- **T6, one agent's update repaints only its node and the chrome it changes.** Left:
  - Nothing is rewritten while the tab is hidden.
  - Blink's committed object heap within twice its live over an hour, and the V3 budgets for the map.
  - The production build is not minified (Svelte's runtime is 226 KB unminified).
  - `.svelte` files are not type-checked: no `svelte-check` in `dev/check`, and `deno check` skips `.svelte.js`.
  - `node_modules` is about 150 MB a clone, most of it mermaid's dependencies though only its prebuilt bundle is used, and nothing deletes a clone's `node_modules` or a drive brain's `page/` build.
  - `build.rs` rebuilds the whole page (without mermaid, about 4 s) on any change under `src/page`, and `demos/fly-cost`, `demos/map-smooth` and `demos/themes/themes.mjs` build it whole on each run.
  - A drive brain's watch build holds about 400 MB, its heap bounded at 512 MB.
  - No audit of the npm packages' advisories or licences: `.npmrc` turns `npm audit` off, and the licence texts live only in each package and the banners the bundles keep.
- **T7, a card opened and closed leaves nothing behind.** Left:
  - The composer (`compose.js`) onto a component, and its `dataset.key` memos with it.
  - The V3 input budgets are times, so the long run's, which hasn't been run on T7 or T18.
- **T18, the open chat draws only what changes.** Left:
  - A reply whose block marked folds into the next (a link definition) stops drawing incrementally for the rest of that reply: correct but slower. A reference link defined in another block draws as text until the entry lands.
  - The count of turns landed while he is scrolled up counts turns that land, not a reply still streaming.
  - A result's image is fetched when its row opens, so opening one shows its room empty for a moment.
- **T19, a card flies on the browser's own frames** (`carry`, `depart` in `camera.js`; `arrive` in `card.js`; measured by `demos/fly-cost`). Left:
  - Whether a flight holds a real screen's frame rate is unmeasured: a Chromium the scripts launch rasters and composites in software, and one a machine keeps (`dev/chromium.mjs`) has a real GPU but no screen.
  - Drawing the log holds the page's thread, so the map parting behind the card can hitch as the words come; the card doesn't.
  - Three chats clicked in quick succession: the first one's picture goes at once if it is still closing when the second one's is taken, since a new view transition ends the one before (`depart`).
  - A chat asked for from an open card that has not come in 5 s is given up, with a word in the card (`expect`): the brain never says that it has no such chat.
  - A chat with a mermaid diagram draws it in one task after the card lands (180-320 ms).
  - A spawn's landing costs the page's thread about 100 ms on a desktop and 340 on the phone (his biggest project, software raster): most is taking the change, laying out and placing (`map.js`), and its glide is about 45 ms of CPU a frame at the phone's speed.
  - A switch on the phone has its longest task near the 50 ms budget (41 to 58 ms): the frame that parts the map for the next card as the leaving one's closes up.

### V4, a spawn lands where it belongs, and nothing else moves

- **T9, the composition is the page's layout.** On the work brain's biggest project of 25 Dec (2347 nodes, 200 finished agents each with a line down to the planned join, replayed in node on the laptop) an append costs about 180 ms median and 320 ms p90, nearly all of it lines, on a worker, and a fresh layout about 330 ms; in the browser four times that. Left, in order:
  1. An append under his biggest live chat still costs the page's thread about 220 ms on the phone profile, its longest task 55 to 100: taking the change and the layout's input from every node of the project (`projectsOf`, `input` in `map.js`), reading the 1000 to 1600 lines of its 2100 that the worker sends, and sharing them out (`runsOf` in `draw.js`). Its glide bends only the lines in sight.
  2. The heaviest tenth of appends move an older sibling's subtree: a running sibling pushed outward flattens its start line, the 60° rule re-heights that gap, and every row below moves, so ~2000 of ~2600 lines change (~10 ms of routing, ~20 of crossings, ~20 of strings). Fewer lines have to change: item 4 and the 60° rule.
  3. Structure, ranks and lines from what changed. Composing walks the whole project and `Lines` walks it again (7 ms of a median append together), and a finish re-rows up to 30 nodes of the past. Then composing on the page's thread, with boot and catch-up in slices of under 8 ms, viewport first, since the same graph gives the same picture on every device: the layout workers, the kept layouts (`kept.js`'s layout half) and the crossing between them (`demos/map-heals`) go, and with them their faults (a reload while agents work can miss a kept layout; a project that keeps changing has its whole layout written every 5 s; one whose layout fails twice holds the whole map until the next change).
  4. Sides that don't flip: an append can move an older sibling across its parent's line (nearer side). A side kept from the child's first layout redraws 60% less and breaks every device agreeing; the bag alone does too and is pure, but its map is 1.5× wide and 1.7× tall. Undecided.
  5. The band's view: while Max's view is at the present, it follows the band, and slides glide keeping what is under the pointer still. Not built.
  6. Boot draws the map's first view in one task: about 350 ms of CPU on the phone profile (1.7 s there), 140 on a desktop. Most is measuring every label for the layout's input, then the strings of the lines in sight (`draw.js`, `layout.js`).
  Done when the V4 budgets hold on the phone profile, two tabs and a reload give the same positions, and T1's measures stay as above; then `pin-look` is deleted (with T12, whichever is later).

### V5, opening a chat costs a screenful

- **T10, a new entry costs its own bytes** (`crates/face-web/src/range.rs`). Left:
  - Finding where a neighbouring version lands (`landing`) walks that version's whole subtree, for each served entry that has versions, on every read that serves it, so opening or scrolling to an early edit in a long chat walks the other branch whole. The soak's long chat has no versions, so `head-move-versions` 0 doesn't measure it. The fix is each version's landing kept in the fold, shown by a soak chat with an early edit and a long branch either side.
  - Each read walks its context from the head to the root (`head-move-chain`), because a range counts positions from the context's start; a depth kept per entry in the fold would make it the entries served.
  - No button on the page makes a reply's second version, so a reply's arrows, its landing at a version's last response, and the count a response two calls gave (`tries`) are untried.
  - An answer that doesn't join is reported and the chat stays undrawn until its head moves again, with no whole read to fall back on.
- **T11, a chat of any length opens in a screenful** (`crates/face-web/src/bound.rs`; `log.js`, under "Pages" and "Holes"). Left:
  - The heap budget (< 10 MB wherever scrolled) and first screen within 100 ms of its bytes are the long run's, which hasn't been run on T11.
  - Opening the first chat on the phone has tasks of 0.1 to 0.2 s, at four times a desktop's time (three of his chats, by a loop timed in the tab). Most of the longest is shaping text for the first time (about 28 times what the same text costs once warm), then the first use of the Markdown reader, so what matters is how much text is laid out before the first words. Drawing what he can't see only when the page is idle (`requestIdleCallback`) made the tap no faster than a frame between slices, and `content-visibility` was turned down because its guessed heights would move under the wheel and the stop at the page's top.
  - The context's mix reads the whole context once each time it opens: about 50 reads of 96 KB for a chat 100× today's longest. The brain computing the mix would cost its bytes alone.
  - What anyone wrote is served whole however long, so a megabyte Max pastes, or a mandate quoting one, comes whole on each read near it. Each cut result keeps at least 1 KB, so an entry of hundreds of results passes 32 KB.
  - A tool's result that is JSON text, once cut, is no longer JSON, and draws as text rather than as its fields.
  - Show all draws the whole entry however large; T17 bounds it.
- **T17, an entry of any size opens in pieces** (face and page). Find and links reach any entry of a chat (`find.rs`, `find.js`). Left: a hit inside a tool result too long to come whole draws all of that result, as Show all does, so a 40 MB one is slow; and a link names an entry, not a place in it. Done when a 40 MB entry opens within V5's budgets, with a find hit and a link in its middle shown in place.

### V6, weeks of history cost nothing

- **T12, finished work folds once Max has seen it.** The rule is `attention::Folds` in core. Left:
  - A folded root's rows are still derived on every fold, only not sent, since `/view` and every demo read every row; V6 limits derivation to wanted rows, and with it the per-link costs: `Folds::reopened` walks every fold per link and `Focus` change, the face's `folded()` scans every row per link, and the folds are derived again on each fold.
  - "A week of history adds < 10%" is not asserted: the soak's work is all younger than a day, so nothing in it folds unseen.
  - The pictures for Max (T1's snapshot folded beside it unfolded) aren't made: `demos/graph-upright/face.mjs` draws a saved `/view`, which holds every row and no summaries. They need the rows of a link that folds, captured from a brain on the snapshot.
  - A finished task with no node (one that failed before its first leg) can only be shown by opening its card, so otherwise it folds after a day, marked new.

### The soak

- **T14, the soak demo** (`demos/soak`; how to run its quick, long and `--tab` modes is its top comment). Still to add: T6's DOM writes as a count budget (a MutationObserver over the page while an agent whose card is closed takes a turn: none but its node's marks), the chat 100× today's longest, and two tabs laying out alike.
- **T16, a real hour replayed** (demo). An hour of Max's real work, from `dev/snapshot`, redacted (text replaced with filler of the same length, names hashed, sizes and shapes kept), replayed into a throwaway brain at its own pace or faster, under the soak's assertions in its long mode. Done when it runs from a snapshot with one command and leaves no unredacted text on disk.

## Budgets

At ten times today's work (the 17 Dec work snapshot's tasks and legs ×10, ten agents streaming at once), the times on the phone profile. Its 4× throttle is not 4× on every machine: in the Edge on Max's laptop a fixed loop ran 5 to 22 times slower under it, changing within minutes, so time a loop in the tab first and set the rate that gives 4×. Each holds from its version on. "Quick" budgets are counts, asserted after each push; "long" ones are times and memory, measured by hand (app-perf, fly-cost, the soak's `--long` and `--tab`); "rehearsal" ones are counts on each machine's own data, before each deploy.

| What | Budget | From | Check |
|---|---|---|---|
| Visible and idle, agents busy offscreen | no animation frames; at most one wakeup per 4 s (the keepalive), counting the page's own timers and frames: until V2 the link brings every agent's stream to every tab, so its messages are V2's budget | V1 | quick |
| Layouts | one per change to the graph, and after a reload one more of each project drawn from its kept layout, by its worker; none from time alone. The soak counts a layout as a call into `layout-worker.js`; T9, once it removes the workers, re-points it, ideally at a `performance.measure("layout")` the page makes | V1 | quick |
| A usage tick on the wire | < 1 KB | V1 | quick |
| Longest task, anywhere (boot, catch-up, append, update, applying a frame) | reported with its stage from V1; < 50 ms from V4 | V1, V4 | long |
| Live bytes with no card open | 0 | V2 | quick |
| A hidden tab | no bytes but pings and a change of his queue; one Step when shown | V2 | quick |
| A model response, no card open | < 5 KB | V2 | quick |
| A relink mid-stream; a dropped, duplicated or delayed frame | no text resent; afterwards the rows equal a fresh tab's | V2 | quick |
| A `Focus` statement with no answer | shown as behind from 1 s; relinked by 5 s | V2 | quick (not yet asserted; T5's Left) |
| Applying what arrives, ten agents streaming and one card open | p95 < 4 ms per animation frame; none over 8 ms | V2 | long |
| One task's update | DOM written only for that task | V3 | quick |
| Page work for one task's update | < 2 ms | V3 | long |
| Input to response (open a card, type) | p95 < 100 ms to something moving, for a card a frame or two; its words readable by 150 ms, before it lands | V3 | long |
| A Step's arrival to its pixels | p95 < 50 ms | V3 | long |
| 50 cards opened and closed | heap back within 2 MB of where it started | V3 | quick |
| A card's flight | its motion the browser's own, the log's words drawn in it, a flight cut short left as one whole card or none and never moved by the cut, and the lines it writes in any frame under a fifth of the map's; its longest task under 50 ms on the phone (demos/fly-cost) | V3 | quick; the time by hand |
| One append in the biggest project | its block and the blocks above it recomposed; others moved only rigidly, rows below a grown gap together | V4 | quick |
| A finish or compaction that deepens the past | its own block and those above it recomposed; the band moved as one transform | V4 | quick |
| One append's page work | < 2 ms | V4 | long |
| A reload | the viewport drawn within 0.5 s of CPU | V4 | long |
| Opening a chat 100× today's longest | < 200 KB fetched | V5 | quick |
| A find hit or a link inside a 40 MB entry | the hit shown in place; < 200 KB fetched | V5 | quick |
| The same chat | first screen < 100 ms after its bytes; heap grows < 10 MB wherever scrolled | V5 | long |
| A page added or dropped in the log | the text at the view's top moves < 1 px | V5 | quick |
| A week of history | adds < 10% to boot bytes, rows and memory | V6 | quick |
| Any address of the page on real data: the map and each live chat of a copy of the machine's database | < 30,000 DOM nodes once settled (under 5,000 on work on 22 Dec); its biggest accessibility tree and longest task reported | V5 | rehearsal |
| Hours of use at 10× | renderer footprint < 150 MB (345-390 MB today): V8 in every isolate < 40 (76-106), Blink's object heap committed < 2× live (101 for 10), malloc and PartitionAlloc < 60 together (100-130), wasm < 20 (16); its tiles and WebGL in the GPU process < 50 (52-120); each flat however long it is used, which `--long` holds at today's size | V6 | long |

## For Max

- **T12, his to veto.** His map with finished subtrees folded, beside it unfolded (not made yet: T12's Left), and the rule for what counts as shown to him. Predicted answer: he keeps it, perhaps with another delay than 30 min. A veto is one predicate.
- **The write-up, owed** by the orchestrator once this plan's checks end: each version as a situation in his day with its real numbers.

## Decided, shown rather than asked

- A finished node with nothing after it sits as early as its slack allows.
- The present is a band that moves as one (built), and the view follows it while Max is at the present (T9, not built yet).
- A build step and Svelte 5 (Max's pick, 21 Dec: "it's obviously patently overdue for a build step").
- Finished work folds 30 min after Max has seen it (T12).
- Agent output never reaches a disk cache (T10). The tab's own store keeps shared rows only, never a card's detail (T13).
- One connection per tab, not one per browser through a SharedWorker: a hidden tab costs nothing. Revisit if he keeps several tabs open.

## Not covered yet

- **Accessibility.** No non-visual equivalent of the map exists or is designed. After T9 the block tree makes an outline cheap (tasks nested as they compose, with their state); it gets its own task then. Covered meanwhile: T9's slides respect reduced motion, T11 keeps focus, selection and screen readers working over loaded pages, and T18 announces streamed text per block.
- **The laptop's memory.** The lockups are the whole laptop running out, mostly outside the page: on 17 Dec the WSL VM held 23-25 GB of its 32, and Edge's GPU process swung between 1 and 8 GB with the harness tab hidden too. What drives the GPU process is not yet found (Zoom's web client was in a meeting at the time); finding it needs a tab closed or hidden on purpose, which is Max's.
- **The brain's own cost.** While Max can see a tab, each fold derives the rows of what isn't folded away, and one summary for each folded root; a folded task's rows are derived only for a tab that has its root open, or for `/view` (`Face::unfolded`). On his data of 23 Dec (1467 tasks, 126 of them not folded away) that took 70 ms, where every row took 200. What is left is mostly the scan of every model call for the replies his Stop cut (15 ms) and the rows of the tasks not folded. T5 reports what each link costs, V6 limits derivation to wanted rows, and incremental derivation waits for Dalkaline.

## Dalkaline

Max's harness moves onto Dalkaline early 2027, and today's harness is its named anti-goal. This plan doesn't wait for it, and builds on today's substrate. Left for Dalkaline: projections worked out from observed reads, incremental row derivation at the brain, and replication in place of each link's diff.
