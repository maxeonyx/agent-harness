# Fast page

The plan for making what the page costs follow what is on Max's screen, or what just changed. On 17 Dec 2026 his tab used 400-700 MB, kept a core busy and locked up his laptop. Read this before changing what the page, the face or the link costs. Delete each part here as it lands: what is built is described in the code's docs.

## The cases

What was found on 17 Dec, generalised as kinds of problem in https://github.com/maxeonyx/dalkaline-design/issues/1. The code reading and the measurements are the harness tasks `a16ef10f3b3ca1ba.132277.2` and `.1`. The versions below name these numbers.

1. The map's layout re-solved each project from scratch whenever its input changed, and its input held the clock (where the newest running leg ends): 13-19 s of CPU and +220 MB a time, four times in 30 min.
2. The 1.39 MB harness row, mostly outside tails nothing reads, went to every tab on each usage tick, about every 20 s.
3. The text of every agent's stream stayed in the tab for the tab's life.
4. The blobs' animation ran every frame while any agent anywhere was busy, offscreen too.
5. Each refresh rewrote every node's DOM, and the usage and others lists were replaced whole.
6. A 1 s interval redrew the panel.
7. Every tool row's details, and a copy of every text block's HTML, were built up front.
8. Each move of a chat's head refetched its whole context, and 20 were kept.
9. Each message recomputed the whole page.
10. A boot started from nothing: 3.1 MB parsed and every project laid out, 9-14 s of CPU.

Where the 400-700 MB goes, read from Chrome's memory dumps of his live tab, 2-2.5 h after it opened (T0, 17 Dec, Edge 159 on an Iris Xe laptop, whose GPU memory is the laptop's RAM). The renderer's footprint held at 345-390 MB through 35 min, visible and hidden:

| Bulk | MB | What it is |
|---|---|---|
| Blink's object heap (Oilpan) | 101 committed, 10 live | 89% fragmented: the pages left behind by DOM churn's peaks, never handed back |
| V8, the page's thread | 55-63 | rows, the Mirror and the page's caches |
| V8, six workers | 21-43 | up to four layout workers, the painter and the kept-worker, each its own isolate |
| malloc | 63-85, 65 live in 221k objects | Blink and V8's native side: style, layout, strings |
| PartitionAlloc | 39-47, 33 of it the buffer partition | strings and byte buffers: markup, text, frames |
| GPU command and transfer memory | 12-40 | shared with the GPU process, for the blobs' WebGL and raster |
| wasm | 16 | the tab's memory, at 2 h |

In the GPU process besides: raster tiles 26-87 MB, with what is on screen, and the blobs' WebGL 26-33 MB (a 27 MB drawing buffer). The DOM held 1.8-4k nodes, a different count at nearly every 30 s sample, hidden too: churn of the kind that leaves Oilpan fragmented. No relayout burst came in the 35 min watched; between dumps the workers' heaps fell from 43 to 21 MB, so a burst's +220 MB most likely lands there, and leaves some of it.

The lockups are the laptop running out of memory, and the tab is a small part of it: the WSL VM held 23-25 GB of its 32, and Edge's GPU process swung between 1 and 8 GB every few minutes, with under 400 MB of it in Chrome's own accounting, the same while the harness tab was hidden. At 12:55 Windows had 312 MB free and 1.3 GB of commit left.

## The goal

- Idle, the page wakes for nothing it doesn't show.
- Its memory stays flat for days.
- No task runs over 50 ms on the phone profile (Chrome's 4× CPU throttle).
- A spawn joins the map within a frame, and nothing unrelated moves.
- A reload draws at once, and opening a chat costs a screenful.
- Every cost scales with what is on screen or what changed, at ten times today's work and a hundred times today's longest chat.

## The model

- **Change** is the substrate's `Step` of rows, brain to tab. On the page, the Mirror's changed keys, taken once a frame, each feed the one place that draws them.
- **Demand** is `attention::Focus`: whether Max can see the face, its open card, and the folded work he opened. The tab states it on its link, with the first frame and on every change (the substrate's `Up` gains the follower's want), and it is never stored. It ends with the link, so a face that crashed, slept or closed shows Max nothing, and a relink states it afresh. The face cuts each link's rows, detail and live progress to it, and answers each statement with a Step. Max is looking at a face while it is linked and visible. A link that states none (a tab on an older build) is sent everything, and doesn't count as Max looking.
- **One owner for each part of the map's state.** What a node is, and whether it is folded: the brain, in its rows and summary rows. Which finished tasks Max has been shown: the brain, from the page's `Shown` statements (T12). What Max opened (the card, the roots he unfolded): the page's `Focus`, restated on each link. Where a node sits: the layout, a function of the rows it is given. Hover, selection and the viewport: the view. Effects draw and decide nothing.
- **Position.** A row is found by its digest, a place in a chat by its entry and a byte offset in it (so a context by entry range), a value over a few kB by reference, and a live stream by its identity (the call and its attempt) and a byte offset. Each has an answer for a position that no longer exists. A stream the face doesn't know (after a brain restart or a retry) starts again from 0, and an ended one is superseded by its record. A range from an entry the head doesn't descend from (after a compaction or a version split) is answered with the tail from the head, marked as a reset.
- **Time.** No view reads the clock. Rows are a function of the state, and what flips with time alone (a limit lifting, a reading going stale, a fold falling due) ships as the instant it flips. The brain applies its instants on its own clock, where it serves a link. The page has one clock, the only reader of the device's clock. It keeps brain time (the face stamps its clock on each link frame) and wakes once, at the earliest instant anything in view flips. Nothing aggregates "latest anything".

## Failure, skew and load

- **A statement with no answer.** Each `Focus` statement carries a number, and the Step that answers it names that number. If none comes within 5 s, the tab relinks, which states its `Focus` afresh; from 1 s it shows the view as behind, as the liveness dot shows a lost link. A hidden page runs nothing: the brain pings its socket, which the browser answers without waking the page, and drops a link that leaves two pings unanswered. So a lost "hidden" costs only bytes, and a lost "visible" is caught by the deadline, since the page that stated it is running.
- **Duplicates and gaps.** Applying is idempotent: a row is set by its digest and a piece by its offset, so a duplicate changes nothing. A Step names the time of the rows it follows (`since`), and a piece its offset, so a Step that follows rows the tab doesn't hold, or a piece whose offset skips ahead, makes the tab relink.
- **Builds that differ.** Each new thing the link carries is offered through `/wiring`'s `can`, as `hold` is: the tab states `Focus` only to a face that offers it, and the face sends summary rows only to a link that stated one. A tab on another build reloads only when nothing would be lost (`tab.js`'s `reloadIfIdle`: Max not typing, nothing held, every record the brain's). So after a rollback, tabs on the new build speak the old protocol until they reload onto the old build.
- **Load past the budgets.** The face computes each Step as it sends it, so a tab that falls behind gets the newest rows once, not a queue. The page sheds, in order: the blobs' animation (they still draw), glides (they jump), the detail of marks outside the viewport, and the open card's streamed text, down to 4 updates a second. It never sheds input, the queue, Max's drafts or the words he is reading.

## The map's layout: composed, not optimised

The page's only layout since 21 Dec (Max's pick; `page/layout.js`). Across, each life is a block: its dots on one vertical line, and its children's blocks beside the line, packed against each other by per-row contours (Reingold-Tilford over rows). Children nest: the one that starts last goes innermost, and of those from one dot the one read first. Each takes the side where it sits nearer the line, a crossing of its result counting as a little further out, so a fan spreads evenly and trades a few crossings for it; when neither is nearer, the side its life's bag deals it. One whose start or result goes by others stands out as far as they do, so its line runs out to it and back, and never bulges past it. A life that carries on from another's last dot stands right below it. A line that crosses rows has a lane beside its block, down to the life that reads it, its parent or one further up; lanes bend where blocks don't, so a long line pushes no block out, and each line is pulled tight through its lane, straight unless a dot or a lifeline is in the way. A block's arrangement is a pure function of its nodes, in ranks relative to its own top, and of its children's contours, memoised by that content (`Composer`, one per project, kept between layouts). Edges outside the tree (joins, dependencies across families, forks from another's leg) are routed over the composed positions with today's look. The lines are kept between layouts too (`Lines`, kept by the `Composer`): rows' y count from the top, so an append leaves the rows above it where they were; a line is routed again only when its ends, the rows it crosses or its ports changed, and its crossings, gaps and sheet are found again only for it and the lines it crosses or touches.

Against the solver it replaced, on Max's map (22 Dec, the ten projects of more than 60 nodes): 6 times faster (39 ms to 257 for all ten), with 379 crossings to 435 and a quarter less line run bunched, as tall (1.02×) and 1.19× as wide. The width is the model's: a life is one straight column for its whole life and its block is rigid, where the solver could tuck pieces of different subtrees into each other row by row.

Down, the rows stay as today, kept local:

- A past node's rank is one below its lowest dependency. A new node has no dependents, so an append changes no other node's rank.
- The present is a band: every live node on its first row, planned work below by its own dependencies. Ranks inside it count from the band's top, and a live lifeline in a contour is a run open to the band, not to a row number. The band's place, one below the deepest row the past reaches, is one number per project, kept outside every memo key, as the ruler is. So a finish or a compaction that deepens the past recomposes its own block and the blocks above it, and moves the band as one transform; no other block recomposes. While Max's view is at the present, the view follows the band, so the live work he watches stays still and the past moves up, as a log follows its tail only at the bottom.
- A finished node with slack sits by its neighbours' times. One with nothing after it sits as early as its slack allows, which is where today's layout puts it once it has been finished a while; today it drifts with the clock.
- Row heights are a per-project ruler, kept by counts per row and gap and applied when drawing. Memo keys hold ranks, never heights, so a ruler change recomposes nothing. A gap that grows moves the rows below it together.

So an append recomposes its block and the blocks above it. Everything else keeps its shape and at most slides, rigidly, as one transform, except that an older sibling can flip sides when a newer one changes which side is nearer (T9, open). A slide glides (at once with reduced motion), and the view compensates so whatever is under the pointer or a finger stays put. Appends compose on the page's thread. Boot and a catch-up compose in slices of under 8 ms, the viewport's projects first; if the phone profile still shows a task over 50 ms, the same module runs boot and catch-up in one worker. The same graph gives the same picture on every device and every open, so nothing is kept: the layout workers, kept layouts (`kept.js`) and JSON signatures go.

| Beaten | Why |
|---|---|
| Warm-start today's solver | Still costs the whole project per change, and can move anything. |
| A fast global solver with a stability penalty | Near today's look, but an append costs more as a project grows, and each device's picture depends on when it opened. |
| Re-optimise a local window per change, as a fold kept in the store | Keeps today's objective, but needs an event order, a window rule and stored positions. |
| Layout in the brain | Devices agree, but the brain can't measure the browser's text, and it is the uptime process. |
| Layout in the tab's wasm | Deterministic, but loses the edit-and-reload loop his look tuning ran on. It stays possible, since the layout becomes a function over typed arrays. |
| Never-move online placement; time as the y axis; force-directed | Degrades without bound; changes the rows' look he tuned; costs work every tick. |

## Checks

One demo, `demos/soak` (T14), runs two ways, split by what they measure. Max, 29 Apr: cheap tests in the inner loop, expensive ones in the outer.

- **Quick, on main after a push, minutes.** A short scripted run at today's shape (the long run grows to ten times it: building 10× takes today's brain tens of minutes at one core, since each fold derives every row, so quick moves to 10× once V6 limits derivation), asserting the budgets that are counts: bytes, wakeups, layouts per change, DOM writes per update, blocks recomposed and nodes moved per append, rows equal to a fresh tab's, text resent, ranges joining up. Counts don't depend on how fast or loaded the machine is, so the run doesn't flake, needs no phone profile, and can be capped hard: CI runs it on main, and by hand it runs in `harness-soak.slice` (inside `harness.slice`) at one core (`CPUQuota=100%`) and idle IO, like the long run, with its browser in the same slice (Chromium has no session bus there, over which it would move itself out to `app.slice`). The cap costs only wall time. A breach fails the verdict.
- **Long, by hand, hours.** The budgets that are times and memory: latency percentiles, the longest task, heap and renderer memory flat over 8 h, on the phone profile. It runs on `main` once a version is in, by hand, one run at a time, at no more than one core (`CPUQuota=100%`) and idle IO, so Max's machine stays responsive. A breach is a todo item for the version that set the budget.

Beside the soak's, the deploy rehearsal holds one count budget on each machine's own database: each address its page opens (`look` in `crates/limb-machine/src/relaunch.rs`) holds at most 30,000 DOM nodes, so a page that draws far more than it shows on Max's biggest projects is refused before it deploys, on any machine's load. A breach refuses the build.

## Versions

Each version is a moment in Max's day. What is built is described where it is written; here is what is left of each, by the task that found it. Left to do as tasks of their own: T9's list, then T17 and T16.

### V1, a tab left open costs nothing (cases 2, 4, 6, and the clock half of 1)

- **T1, the pinned look.** The snapshot (17 Dec, 2.1 GB) and the pin (`afe4613`) are in `~/agent-harness-work/pin-look` on mc-wsl-fd, private and outside every repo, `pin` naming the pin. A look change runs `demos/graph-upright/pin.sh` with that directory in its clone, naming only the areas and sizes it touches; `compare.sh` then says first whether its build made the same map of the snapshot, then which pictures differ from the pin's by more than its tolerance, set beside them. The pin is the map's final state, unfolded, and its whole areas as the page folds them at the snapshot's time. The directory is deleted (safe-rm) by whoever finishes the later of T9 and T12.
- **T2, nothing in view moves, so nothing runs.** Left:
  - The face stamps its clock on each link frame, offered through `/wiring`, which gives the page's clock its offset and the health sample its brain-to-pixels and stream lags (it has arrival-to-drawing only). Until then a hold flips on the device's clock.
  - A tab that locks up sends no health sample until it recovers, so a lockup that never ends shows only as samples missing, which nothing watches for.
  - An open card with a streaming agent cost the page's thread 130-213 ms a second, untraced; and `demos/app-perf/blobs.mjs` has not finished a run in its final form, so its desktop limit of 12 frames a second is untested.
  - Tried and not taken: spinning the marks by CSS animation on the compositor cost Chromium's processes as much CPU as drawing 13 frames a second (an Iris Xe under WSL). The canvas's size isn't a cost either: the frame rate is.

### V2, a tab is sent only what it shows (case 3, orphan replicas, the 20 ms poll)

- **T4, the card's fields go only to the card, and no row reads the clock.** Left:
  - `/outside` still reads the clock for staleness (an endpoint, not a row).
  - Which hold wins (sign-in, the limit, the cap) is written twice, in core's `State::hold` and the page's `holdOf`, with nothing keeping them in step, and nothing checks a hold flipping on the page's clock with the brain silent.
- **T5, a tab is sent what it shows** (`crates/face-web/src/link.rs`). Left:
  - A catch-up Step isn't split: its longest task ran 13 to 55 ms on a loaded VM. Frames are applied on the page's thread; if that misses its budget, the link and the Mirror move to a worker.
  - The soak asserts no line for the `Focus` deadline (behind from 1 s, relinked by 5 s).
  - Opening a card on a task whose sheet Max hasn't seen may land at the live end rather than the sheet, since the landing (`land`, `stick` in `log.js`) runs before the `detail:` row says the sheet is there (unconfirmed).
- **T13, hiding writes nothing.** Left:
  - Two tabs on one device keep into one store, so the map drawn before the brain's answer may show the other tab's rows.
  - Nothing asserts that a reload draws at once against a time: the soak reports `reload-first-node`, and app-perf deltas' `open` needs a recorded stream from a brain carrying real work.
  - `apply` in `tab.js` sizes the frames' buffer at 3 bytes a UTF-16 unit, so a cold open's View grows the wasm's memory to three times its size.
- **T15, faults on the link** (`demos/soak/faults.mjs`). Left:
  - Nothing checks that words or a Stop sent across a cut or a sleep arrive exactly once. Each fault runs once and alone.
  - The comparison is of what crossed the link, not the page's own Mirror, so a page that misapplies a frame it received isn't caught. Run after the faults, the reload stage found the page's own rows about ten Steps behind what the proxy had delivered, five times in five, with no relink. Not found whether the page drops frames it received (`apply` in `tab.js` discards a batch whose link closed before its animation frame) or the proxy counts frames it never delivered; the reload stage runs before the faults, so this is unasserted.

### V3, an update costs what it changed (cases 5, 9)

- **T6, one agent's update repaints only its node and the chrome it changes.** Left:
  - Nothing is rewritten while the tab is hidden.
  - Blink's committed object heap within twice its live over an hour, and the V3 budgets for the map.
  - The production build is not minified (Svelte's runtime is 226 KB unminified).
  - `.svelte` files are not type-checked: no `svelte-check` in `dev/check`, and `deno check` skips `.svelte.js`.
  - `node_modules` is about 150 MB a clone, most of it mermaid's dependencies though only its prebuilt bundle is used, and nothing deletes a clone's `node_modules` or a drive brain's `page/` build.
  - `build.rs` rebuilds the whole page (without mermaid, about 4 s) on any change under `src/page`, and `demos/fly-cost`, `demos/map-smooth` and `dev/theme-check.mjs` build it whole on each run.
  - A drive brain's watch build holds about 400 MB, its heap bounded at 512 MB.
  - No audit of the npm packages' advisories or licences: `.npmrc` turns `npm audit` off, and the licence texts live only in each package and the banners the bundles keep.
- **T7, a card opened and closed leaves nothing behind.** The log's entries are write-once DOM builders, not components: an entry never changes, so a component each would cost memory for reactivity nothing uses. Left:
  - The composer (`compose.js`) onto a component, and its `dataset.key` memos with it.
  - The V3 input budgets are times, so the long run's, which hasn't been run on T7 or T18.
- **T18, the open chat draws only what changes.** Left:
  - A reply whose block marked folds into the next (a link definition) stops drawing incrementally for the rest of that reply: correct but slower. A reference link defined in another block draws as text until the entry lands.
  - The count of turns landed while he is scrolled up counts turns that land, not a reply still streaming.
  - A result's image is fetched when its row opens, so opening one shows its room empty for a moment.
- **T19, a card flies on the browser's own frames** (`carry`, `depart` in `camera.js`; `arrive` in `card.js`; measured by `demos/fly-cost`). Left:
  - Whether a flight holds a real screen's frame rate is unmeasured: headless Chromium rasters and composites in software.
  - Drawing the log holds the page's thread, so the map parting behind the card can hitch as the words come; the card doesn't.
  - Three chats clicked in quick succession: the first one's picture goes at once if it is still closing when the second one's is taken, since a new view transition ends the one before (`depart`).
  - A chat asked for from an open card that has not come in 5 s is given up, with a word in the card (`expect`): the brain never says that it has no such chat.
  - A chat with a mermaid diagram draws it in one task after the card lands (180-320 ms).
  - A spawn's landing costs the page's thread about 100 ms on a desktop and 340 on the phone (his biggest project, software raster): most is taking the change, laying out and placing (`map.js`), and its glide is about 45 ms of CPU a frame at the phone's speed.
  - A switch on the phone has its longest task near the 50 ms budget (41 to 58 ms): the frame that parts the map for the next card as the leaving one's closes up.

### V4, a spawn lands where it belongs, and nothing else moves (case 1, the layout half of 10)

- **T9, the composition is the page's layout.** On his biggest project (its last quarter, 1440-1919 nodes, replayed in node at nice 19) an append costs about 4 ms median, 8 ms p95, of composing and 4-5 ms median, 58-68 ms p95, 89-126 ms at most, of lines, on a worker; a fresh layout takes 71 ms. Composing recomposes 6 blocks median, 49 at most, but they hold ~440 nodes, since the root block of 471 dots is above everything. Left, in order:
  1. The tail is the lines an append reshapes. The lines' 90th percentile and above are appends that move an older sibling's subtree (40 of the last quarter's 220): a running sibling pushed outward flattens its start line, the 60° rule re-heights that gap, and every row below moves, so ~2000 of ~2600 lines change. Moving the ones that only slide by an offset (a block's lines in a group with a transform) was measured and not built: in those 40 appends 33,205 of 66,846 redrawn lines only translate, but they hold 280k of 1.48M points, so it saves at most ~19% of the work, and Chromium drew a heavy append's lines as transformed paths in 5.5-6.3 ms against 4.5-5.1 joined. What is left per heavy append is routing (~10 ms), crossings (~20 ms) and strings (~20 ms) of ~30k really moved points; below 2 ms there needs fewer lines to change, which is item 4 and the 60° rule, not the drawing.
  2. Structure, ranks and lines from what changed: an append adds a vertex and changes no other longest-path rank, but `byTime` re-rows up to 30 nodes of the past on a finish, so a finish recomposes those blocks. Composing still walks the whole project (structure, ranks, the blocks' memo keys): 4 ms median of an append, and `Lines` walks it again (the ruler, every dot's move, every line's ends and ports: 3 ms, its whole median). Below 2 ms the composer hands `Lines` what changed (dots that moved or changed shape, rows whose y changed), and both start from that; `Lines` alone gains little while composing walks everything, and a layout that changes nothing never reaches it (the map skips an unchanged signature).
  3. Then the page's thread, under V4's 2 ms. A project's nodes and its layout cross to and from its worker as what changed (`listed` in `layout.js`), a kept layout's project is laid by its worker again after the first draw so the first change crosses that way too, and the worker keeps layouts at most every 5 s. Every message names the copy it changes (the nodes' version, the layout's mark, a number taken over all of it), so a side that doesn't hold that copy gets the whole; a crossing that fails, or a worker that dies or gives no answer in a minute, is reported and asked for whole once more (`demos/map-heals`). In his biggest project's replay (last quarter, 220 appends) a median append carries 7 of ~4,350 dots and lines, 6 KB for 3.5 MB; a tenth of them move rows (item 1) and carry two thirds of it, 2.8 MB or more. The soak holds the count (`append-carried-least`, `append-carried-most`). In the real page (991 of its nodes shown, three to five appends, sampled) what the layout costs the page's thread went from 28 ms to 6 on a desktop and from 74 ms to 20 on the phone profile. What is left of that is walking every node: `input` and its comparison (`projectsOf` makes every node of a changed project anew), then `place`'s boxes.
     - The layout is the smaller part. Drawing the append costs about 230 ms on a desktop and 800 ms on the phone beyond what the idle page spends in the same 2 s, nearly all of it the glide: every frame bends lines and sets attributes over the project (`draw.js`'s `place`, `drawEdges` and `drawShare`; `layout.js`'s `paths`), with the blobs. It comes next, since no layout work reaches 2 ms without it: a glide that sets transforms alone, then nodes and boxes from what changed.
     - Left in the crossing, all of which go with the workers and kept layouts:
       - A reload while agents work can miss a kept layout, so that project appears later, once its worker has laid it: rows and layouts are kept on separate 5 s timers, and a kept layout is used only for exactly the nodes it was laid from.
       - A project that keeps changing has its whole layout (3.5 MB for his biggest) written again every 5 s, on its worker; and a write already pending can land once after the tab hides, against the hidden tab's no writes.
       - An append's cost still grows with the map: `heardLayout` copies and checks all the changed project's dots and lines (about 0.7 ms median for his biggest, 4,859, in node on a loaded machine; the check is under 0.2 ms of it), and `place` fills `positions` and `routes` again for every open project.
       - A project whose layout fails twice running holds the whole map at what it last showed, until the next change asks again.
     - Composing on the page's thread, with boot and catch-up in slices of under 8 ms, viewport first, waits for items 1 and 2: today it would bring 8 ms median and 66 ms p95 (in node) onto that thread. The layout workers, kept layouts (`kept.js`'s layout half) and the crossing go then, since the same graph gives the same picture on every device.
  4. Sides that don't flip: today an append can move an older sibling across its parent's line (nearer side), breaking "the rest at most slide". A side fixed by the bag alone is pure but costs compactness; a side kept from the child's first layout breaks every device agreeing. Undecided. Measured on his biggest project's replay (last quarter): today 40 heavy appends redraw 66,846 lines; kept sides, 27 and 27,023, the same final size, lines' p95 65 ms against 88; the bag alone, 28 and 28,989, p95 84 ms, but 1164 × 47909 px against 761 × 27745 (1.5× wide, 1.7× tall). Either removes ~60% of what heavy appends redraw but not the tail: what is left is item 1's re-heighted gap.
  5. The band's view: while Max's view is at the present, it follows the band, and slides glide keeping what is under the pointer still. Not built.
  Done when the V4 budgets hold on the phone profile, two tabs and a reload give the same positions, and T1's measures stay as above; then `pin-look` is deleted (with T12, whichever is later).

### V5, opening a chat costs a screenful (cases 7, 8, and streamed markdown re-rendered whole)

- **T10, a new entry costs its own bytes** (`crates/face-web/src/range.rs`). Left:
  - Finding where a neighbouring version lands (`landing`) walks that version's whole subtree, for each served entry that has versions, on every read that serves it, so opening or scrolling to an early edit in a long chat walks the other branch whole. The soak's long chat has no versions, so `head-move-versions` 0 doesn't measure it. The fix is each version's landing kept in the fold, shown by a soak chat with an early edit and a long branch either side.
  - Each read walks its context from the head to the root (`head-move-chain`), because a range counts positions from the context's start; a depth kept per entry in the fold would make it the entries served.
  - No button on the page makes a reply's second version, so a reply's arrows, its landing at a version's last response, and the count a response two calls gave (`tries`) are untried.
  - An answer that doesn't join is reported and the chat stays undrawn until its head moves again, with no whole read to fall back on.
- **T11, a chat of any length opens in a screenful** (`crates/face-web/src/bound.rs`; `log.js`, under "Pages" and "Holes"). Left:
  - The heap budget (< 10 MB wherever scrolled) and first screen within 100 ms of its bytes are the long run's, which hasn't been run on T11.
  - The context's mix reads the whole context once each time it opens: about 50 reads of 96 KB for a chat 100× today's longest. The brain computing the mix would cost its bytes alone.
  - A link to an entry of a context a compaction replaced lands at the compaction, under the earlier context's heading, not at the entry inside it.
  - What anyone wrote is served whole however long, so a megabyte Max pastes, or a mandate quoting one, comes whole on each read near it. Each cut result keeps at least 1 KB, so an entry of hundreds of results passes 32 KB.
  - A tool's result that is JSON text, once cut, is no longer JSON, and draws as text rather than as its fields.
  - Show all draws the whole entry however large; T17 bounds it.
- **T17, a find hit or a link anywhere in a chat shows in place** (face and page), after T11. Bytes that aren't text come as their size and a download, which find skips. A find box searches the whole chat on the brain, and a link names a place (an entry, and an offset when it points inside one); either loads the page around its entry, and inside a hole T11 left in an entry, the 16 KB around the offset, cut by the brain at line boundaries and set into the hole with the sizes before and after it. More of the middle comes 16 KB at a time when asked for, in place of T11's Show all, and the whole as a download. A hole names its offsets in its string but not which of the entry's strings it is in, which this needs. Done when a 40 MB entry opens within V5's budgets, with a find hit and a link in its middle shown in place.

### V6, weeks of history cost nothing (the rest of case 10)

- **T12, finished work folds once Max has seen it.** The rule is `attention::Folds` in core. Left:
  - A folded root's rows are still derived on every fold, only not sent, since `/view` and every demo read every row; V6 limits derivation to wanted rows, and with it the per-link costs: `Folds::reopened` walks every fold per link and `Focus` change, the face's `folded()` scans every row per link, and the folds are derived again on each fold.
  - "A week of history adds < 10%" is not asserted: the soak's work is all younger than a day, so nothing in it folds unseen.
  - The pictures for Max (T1's snapshot folded beside it unfolded) aren't made: `demos/graph-upright/face.mjs` draws a saved `/view`, which holds every row and no summaries. They need the rows of a link that folds, captured from a brain on the snapshot.
  - A finished task with no node (one that failed before its first leg) can only be shown by opening its card, so otherwise it folds after a day, marked new.

### The soak

- **T14, the soak demo** (`demos/soak`; how to run its quick, long and `--tab` modes is its top comment). Still to add: T6's DOM writes as a count budget (a MutationObserver over the page while an agent whose card is closed takes a turn: none but its node's marks), the chat 100× today's longest, two tabs laying out alike, and hide/show cycles in the long run.
- **T16, a real hour replayed** (demo). An hour of Max's real work, from `dev/snapshot`, redacted (text replaced with filler of the same length, names hashed, sizes and shapes kept), replayed into a throwaway brain at its own pace or faster, under the soak's assertions in its long mode. Done when it runs from a snapshot with one command and leaves no unredacted text on disk.

## Budgets

At ten times today's work (the 17 Dec work snapshot's tasks and legs ×10, ten agents streaming at once), the times on the phone profile. Each holds from its version on. "Quick" budgets are counts, asserted after each push; "long" ones are times and memory, from the long run; "rehearsal" ones are counts on each machine's own data, before each deploy.

| What | Budget | From | Check |
|---|---|---|---|
| Visible and idle, agents busy offscreen | no animation frames; at most one wakeup per 4 s (the keepalive), counting the page's own timers and frames: until V2 the link brings every agent's stream to every tab, so its messages are V2's budget | V1 | quick |
| Layouts | one per change to the graph, and after a reload one more of each project drawn from its kept layout, by its worker; none from time alone. The soak counts a layout as a call into `layout-worker.js`; T9, once it removes the workers, re-points it, ideally at a `performance.measure("layout")` the page makes | V1 | quick |
| A usage tick on the wire | < 1 KB | V1 | quick |
| Longest task, anywhere (boot, catch-up, append, update, applying a frame) | reported with its stage from V1; < 50 ms from V4 | V1, V4 | long |
| Live bytes with no card open | 0 | V2 | quick |
| A hidden tab | no bytes but pings, no writes; one Step when shown | V2 | quick |
| A model response, no card open | < 5 KB | V2 | quick |
| A relink mid-stream; a dropped, duplicated or delayed frame | no text resent; afterwards the rows equal a fresh tab's | V2 | quick |
| A `Focus` statement with no answer | shown as behind from 1 s; relinked by 5 s | V2 | quick (not yet asserted; T5's Left) |
| Applying what arrives, ten agents streaming and one card open | p95 < 4 ms per animation frame; none over 8 ms | V2 | long |
| One task's update | DOM written only for that task | V3 | quick |
| Page work for one task's update | < 2 ms | V3 | long |
| Input to response (open a card, type) | p95 < 100 ms to something moving, for a card a frame or two; its words readable by 150 ms, before it lands | V3 | long |
| A Step's arrival to its pixels | p95 < 50 ms | V3 | long |
| 50 cards opened and closed | heap back within 2 MB of where it started | V3 | long |
| A card's flight | its motion the browser's own, the log's words drawn in it, a flight cut short left as one whole card or none and never moved by the cut, and the lines it writes under 100 kB on the soak's map (the whole map's on each frame would be over 200); its longest task under 50 ms on the phone (demos/fly-cost) | V3 | quick; the time by hand |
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
| 8 h at 10× | renderer footprint < 150 MB (345-390 MB today): V8 in every isolate < 40 (76-106), Blink's object heap committed < 2× live (101 for 10), malloc and PartitionAlloc < 60 together (100-130), wasm < 20 (16); its tiles and WebGL in the GPU process < 50 (52-120); each flat within 10% | V6 | long |

## What changes for Max, and how what he relies on is kept

| Today | Changes in | Kept by |
|---|---|---|
| Ctrl-F finds anything in an open chat | T17 | The browser's find over the loaded pages, and the chat's find box for the rest. Ctrl-F beyond the window is lost. |
| An opened card shows its sheet, Stop's cuts and settled calls at once | T5 | Not kept: they come in the `detail:` row, which the face sends only once the card's `Focus` reaches it, so they fill in a round trip after the card opens, seconds on a loaded brain (shown `behind` meanwhile). Sending the detail of the tasks his pointer is near, or the card asking `/detail/<task>` as it opens, would close it. |
| The present on one row, which moves down as the past deepens | T9 | Kept as the band. While his view is at the present, the view follows it, so live work stays still and the past moves up. |

## For Max

- **T12, his to veto.** His map with finished subtrees folded, beside it unfolded (not made yet: T12's Left), and the rule for what counts as shown to him. Predicted answer: he keeps it, perhaps with another delay than 30 min. A veto is one predicate.
- **The write-up, owed** by the orchestrator once this plan's checks end: each version as a situation in his day with its real numbers.

## Decided, shown rather than asked

- `Focus` rides the link and is never stored (in `crates/core` now). An earlier build's `Fact::Focus` reads as nothing, and only each face's newest is kept.
- A finished node with nothing after it sits as early as its slack allows (T2, pictured).
- The present is a band that moves as one (built), and the view follows it while Max is at the present (T9, not built yet).
- A build step and Svelte 5 (Max's pick, 21 Dec: "it's obviously patently overdue for a build step"), rather than signals with no build: a compiler that turns markup into exact DOM updates, and whose warnings fail the build. ArrayBuffers where the data is bulk numbers (the layout, blobs, node state bits), not for rows: once cut small, a row parses in microseconds.
- Finished work folds 30 min after Max has seen it (its root, and any failure or later finish in it, on his screen while he was there; his chats by their card), stated by the page as `Shown` (T12).
- Agent output never reaches a disk cache (T10). The tab's own store keeps shared rows only, never a card's detail (T13).
- The log's find: the browser's over loaded pages (T11), the brain's for the rest (T17).
- One connection per tab, not one per browser through a SharedWorker: after V2 a hidden tab costs nothing. Revisit if he keeps several tabs open.

## Not covered yet

- **Accessibility.** No non-visual equivalent of the map exists or is designed. After T9 the block tree makes an outline cheap (tasks nested as they compose, with their state); it gets its own task then. Covered meanwhile: T9's slides respect reduced motion, T11 keeps focus, selection and screen readers working over loaded pages, and T18 announces streamed text per block.
- **The laptop's memory.** The lockups are the whole laptop running out (the cases), and outside the page: the WSL VM's 23-25 GB, and Edge's GPU process swinging 1-8 GB with the harness tab hidden too. What drives the GPU process is not yet found (Zoom's web client was in a meeting at the time); finding it needs a tab closed or hidden on purpose, which is Max's.
- **The brain's own cost.** While Max can see a tab, each fold derives the rows of what isn't folded away, and one summary for each folded root; a folded task's rows are derived only for a tab that has its root open, or for `/view` (`Face::unfolded`). On his data of 23 Dec (1467 tasks, 126 of them not folded away) that took 70 ms, where every row took 200. What is left is mostly the scan of every model call for the replies his Stop cut (15 ms) and the rows of the tasks not folded. T5 reports what each link costs, V6 limits derivation to wanted rows, and incremental derivation waits for Dalkaline.

## Dalkaline

Max's harness moves onto Dalkaline early 2027, and today's harness is its named anti-goal. This plan doesn't wait for it: everything is built on today's substrate. It doesn't fight the move either. `Focus` is a subscription stated as an impulse on the link (Dalkaline: a read request is an impulse folded into subscriptions; who is watching is an ordinary view). The row families are a hand-written version of the filter Dalkaline will derive. The clock enters at the edge, at a stated resolution. Live progress is never-stored impulses with positions. Contexts and values are content-addressed, so anything forgotten can be fetched again. The layout is a pure, memoised, incremental view. Left for Dalkaline: projections worked out from observed reads, incremental row derivation at the brain, and replication in place of each link's diff.
