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

Designed, not built, but for the page's clock (`clock.js`, T2) and `attention::Focus`, a type nothing uses yet.

- **Change** is the substrate's `Step` of rows, brain to tab. On the page, the Mirror's changed keys, taken once a frame, each feed the one place that draws them.
- **Demand** is `attention::Focus`: whether Max can see the face, its open card, and the folded work he opened. The tab states it on its link, with the first frame and on every change (the substrate's `Up` gains the follower's want), and it is never stored. It ends with the link, so a face that crashed, slept or closed shows Max nothing, and a relink states it afresh. The face cuts each link's rows, detail and live progress to it, and answers each statement with a Step. Max is looking at a face while it is linked and visible. A link that states none (a tab on an older build) is sent everything, and doesn't count as Max looking.
- **One owner for each part of the map's state.** What a node is, and whether it is folded: the brain, in its rows and summary rows. Which finished tasks Max has been shown: the brain, from the page's `Shown` statements (T12). What Max opened (the card, the roots he unfolded): the page's `Focus`, restated on each link. Where a node sits: the layout, a function of the rows it is given. Hover, selection and the viewport: the view. Effects draw and decide nothing.
- **Position.** A row is found by its digest, a place in a chat by its entry and a byte offset in it (so a context by entry range), a value over a few kB by reference, and a live stream by its identity (the call and its attempt) and a byte offset. Each has an answer for a position that no longer exists. A stream the face doesn't know (after a brain restart or a retry) starts again from 0, and an ended one is superseded by its record. A range from an entry the head doesn't descend from (after a compaction or a version split) is answered with the tail from the head, marked as a reset.
- **Time.** No view reads the clock. Rows are a function of the state, and what flips with time alone (a limit lifting, a reading going stale, a fold falling due) ships as the instant it flips. The brain applies its instants on its own clock, where it serves a link. The page has one clock, the only reader of the device's clock. It keeps brain time (the face stamps its clock on each link frame) and wakes once, at the earliest instant anything in view flips. Nothing aggregates "latest anything".

## Failure, skew and load

- **A statement with no answer.** Each `Focus` statement carries a number, and the Step that answers it names that number. If none comes within 5 s, the tab relinks, which states its `Focus` afresh; from 1 s it shows the view as behind, as the liveness dot shows a lost link. A hidden page runs nothing: the brain pings its socket, which the browser answers without waking the page, and drops a link that leaves two pings unanswered. So a lost "hidden" costs only bytes, and a lost "visible" is caught by the deadline, since the page that stated it is running.
- **Duplicates and gaps.** Applying is idempotent: a row is set by its digest and a piece by its offset, so a duplicate changes nothing. A piece whose offset skips ahead makes the tab relink.
- **Builds that differ.** Each new thing the link carries is offered through `/wiring`'s `can`, as `hold` is: the tab states `Focus` only to a face that offers it, and the face sends summary rows only to a link that stated one. A tab on another build reloads only when nothing would be lost (`tab.js`'s `reloadIfIdle`: Max not typing, nothing held, every record the brain's). So after a rollback, tabs on the new build speak the old protocol until they reload onto the old build.
- **Load past the budgets.** The face computes each Step as it sends it, so a tab that falls behind gets the newest rows once, not a queue. The page sheds, in order: the blobs' animation (they still draw), glides (they jump), the detail of marks outside the viewport, and the open card's streamed text, down to 4 updates a second. It never sheds input, the queue, Max's drafts or the words he is reading.

## The map's layout: composed, not optimised

Across, each task is a block: its legs on one vertical line, its chips beside the legs that started them, and its children's blocks beside the line, packed against each other by per-row contours (Reingold-Tilford over rows). The newest child goes innermost, so an older one still running passes outside it, and each takes the side where it sits nearer the line, its bag's side when neither is. T8 measured the alternative, sides dealt in turn: on his biggest project it was 1.5× wider and 1.8× taller than this. A block's arrangement is a pure function of its nodes, in ranks relative to its own top, and of its children's contours. It is memoised by that content, one entry per block shown. Edges outside the tree (joins, dependencies across families, forks from another's leg) are routed over the composed positions with today's look, redone only near what changed and drawn only in view. Routing is then most of what an append costs: T8 routed every line of the project each time, 106 ms median and 1.6 s at most on his biggest, against 21 ms for everything else.

Down, the rows stay as today, kept local:

- A past node's rank is one below its lowest dependency. A new node has no dependents, so an append changes no other node's longest-path rank. Its row by time (the third point) isn't local: in T8 a finish re-rowed up to 30 nodes of the past and recomposed up to 74 blocks.
- The present is a band: every live node on its first row, planned work below by its own dependencies. That row is the whole project's, one below the past, so it is as wide as all the live work. Ranks inside it count from the band's top, and a live lifeline in a contour is a run open to the band, not to a row number. The band's place, one below the deepest row the past reaches, is one number per project, kept outside every memo key, as the ruler is. So a finish or a compaction that deepens the past recomposes its own block and the blocks above it, and moves the band as one transform; no other block recomposes. While Max's view is at the present, the view follows the band, so the live work he watches stays still and the past moves up, as a log follows its tail only at the bottom.
- A finished node with slack sits by its neighbours' times. One with nothing after it sits as early as its slack allows, which is where today's layout puts it once it has been finished a while; today it drifts with the clock.
- Row heights are a per-project ruler, kept by counts per row and gap and applied when drawing. Memo keys hold ranks, never heights, so a ruler change recomposes nothing. A gap that grows moves the rows below it together.
- Today's rule for those heights, no line between two rows flatter than 60° from upright, is what costs height: a lifeline is straight, so a line between columns changes column in its own gaps, and a far one stretches its gap for the whole project. T8 spreads each change of column over every gap the line crosses, and the nearer side keeps most lines short. That holds his projects to 1.4× today's height (1.3–1.5× its width); with the change of column all in one gap and sides dealt in turn they came out 2.6–3.4× taller. The rest comes from lines of one gap, a child's start and results read the row after, which no placement inside the composition shortens.

So an append recomposes its block and the blocks above it. A result its parent reads is kept clear down to the row that reads it, so that read recomposes the child's block too. Everything else keeps its shape and at most slides, rigidly, as one transform. A slide glides (at once with reduced motion), and the view compensates so whatever is under the pointer or a finger stays put. Appends compose on the page's thread. Boot and a catch-up compose in slices of under 8 ms, the viewport's projects first; if the phone profile still shows a task over 50 ms, the same module runs boot and catch-up in one worker. The same graph gives the same picture on every device and every open, so nothing is kept: the layout workers, kept layouts (`kept.js`) and JSON signatures go.

| Beaten | Why |
|---|---|
| Warm-start today's solver | Still costs the whole project per change, and can move anything. |
| A fast global solver with a stability penalty | Near today's look, but an append costs more as a project grows, and each device's picture depends on when it opened. |
| Re-optimise a local window per change, as a fold kept in the store | Keeps today's objective, but needs an event order, a window rule and stored positions. **The fallback if Max turns the composed look down.** |
| Layout in the brain | Devices agree, but the brain can't measure the browser's text, and it is the uptime process. |
| Layout in the tab's wasm | Deterministic, but loses the edit-and-reload loop his look tuning ran on. It stays possible, since the layout becomes a function over typed arrays. |
| Never-move online placement; time as the y axis; force-directed | Degrades without bound; changes the rows' look he tuned; costs work every tick. |

## Checks

One demo, `demos/soak` (T14), runs two ways, split by what they measure. Max, 29 Apr: cheap tests in the inner loop, expensive ones in the outer.

- **Quick, per PR, minutes.** A short scripted run at today's shape (the long run grows to ten times it: building 10× takes today's brain tens of minutes at one core, since each fold derives every row, so quick moves to 10× once V6 limits derivation), asserting the budgets that are counts: bytes, wakeups, layouts per change, DOM writes per update, blocks recomposed and nodes moved per append, rows equal to a fresh tab's, text resent, ranges joining up. Counts don't depend on how fast or loaded the machine is, so the run doesn't flake, needs no phone profile, and can be capped hard: the reviewer runs it once, on the PR's build, in `harness-soak.slice` (inside `harness.slice`) at one core (`CPUQuota=100%`) and idle IO, like the long run, with its browser inside the same scope. The cap costs only wall time. A breach fails the verdict.
- **Long, after merge, hours.** The budgets that are times and memory: latency percentiles, the longest task, heap and renderer memory flat over 8 h, on the phone profile. It runs on `main` once a version's PRs are in, never on the PR path, one run at a time, at no more than one core (`CPUQuota=100%`) and idle IO, so Max's machine stays responsive. A breach is a todo item for the version that set the budget.

How checks run is the dev-loop design's (branch `MC-dev-loop`). This plan needs three things from it rather than building its own: the gate that runs a PR's declared checks and records the result against its commit; a slot that caps the CPU and IO of the quick checks and the long runs alike, so neither starves Max's machine; and budget numbers kept by commit, so a slope shows before it hurts. Until it supplies them, the reviewer runs the quick check by hand, and the long run is started by hand once per version.

## Versions

Each version is a moment in Max's day, with the tasks that make it. Each task fits one engineer's context, follows the repo's process (its own clone, a PR, a reviewer who runs the quick check), and is named by what changes for Max.

The order: T1 and T14 at once. T2 and T3 next, with T2's leaf placement after T1. V2's tasks: T4, then T5 with T15 beside it, then T13. T6 after T2, then T7. T8 any time after T1, then the ask, then T9 after T6, behind its switch. T10 any time, then T11 after T7. T12 after T5, ideally after T9. T16 after T14.

### V1, a tab left open costs nothing (cases 2, 4, 6, and the clock half of 1)

Today, left open, the tab keeps a quarter of a core busy (415 s of CPU in its first 14 min, boot included), relayouts for 13-19 s of CPU and +220 MB about every 7 min, and is sent the 1.39 MB harness row every ~20 s. After: no layout without a change to the graph, no frame while nothing in view moves, and a usage tick under 1 KB. Predicted gain: the tab's bursts of CPU and memory stop. The lockups are the whole laptop's memory (T0), so they ease by the bursts' 220 MB and no more. Cost: four engineer contexts. Risk: low; the leaf placement changes the look, pictured against T1. Way back: each change reverts on its own.

- **T1, pin the look.** `dev/snapshot` of his work data, then `demos/graph-upright`'s captures, measures and pictures of every project on today's build. Done when they reproduce from the snapshot and every later look change can be shown against them. Built: the snapshot (17 Dec, 2.1 GB) and the pin (`afe4613`: main d6e3bfa with this task's demo scripts) are in `~/agent-harness-work/pin-look` on mc-wsl-fd, private and outside every repo, `pin` naming the pin. A look change runs `demos/graph-upright/pin.sh` with that directory in its clone, naming only the areas and sizes it touches; `compare.sh` then says first whether its build made the same map of the snapshot, then which pictures differ from the pin's by more than its tolerance, set beside them. The pin is the map's final state, unfolded, and its whole areas as the page folds them at the snapshot's time; how the map moves as it grows is T8's baseline to make. The directory is deleted (safe-rm) by whoever lands the later of T9 and T12.
- **T2, nothing in view moves, so nothing runs** (page). Built: the page's one clock (`clock.js`), no intervals, a layout input without the clock and its finished leaves as early as their slack allows (the same pictures as T1's pin), the blobs culled and woken only by what is in view with no depth buffer and a pixel-sized drawing buffer while nothing is in view, the mandates and widths bounded to what is shown, and health samples (`health.js`) through `/report`, with long tasks put down to their stage. Left: the face stamping its clock on each link frame, a change to the link offered through `/wiring` (T5 makes one), which gives the clock its offset and the health sample its brain-to-pixels and stream lags (it has arrival-to-drawing only); the raster tiles' check, which needs a memory dump of his tab; and the budgets on his own tab, read with the soak's `--tab` once `home` runs a build with T2. Also left, from its review: the sample sees the JS heap and wasm, not the renderer's footprint Max sees (400-700 MB), so that stays the soak's `--tab` and long run's to read; a tab that locks up sends nothing until it recovers, when the next sample has the long task and its stage, so a lockup that never ends shows only as samples missing, which nothing watches for yet. The idle budget is measured on a view with no nodes in it: a view showing a seconds label ("12s") wakes once a second until it reads a minute, and a busy blob in view draws frames; both are meant, and neither is budgeted, which the soak's next idle case (a view on a running task) should. The first reload after the deploy probably lays out every project with a running leg from scratch, since their input changed (`[began, null]`), rather than using a kept layout: one cold layout each, once (inferred, not measured).
- **T3, a usage tick costs under 1 KB** (face). Outside tails leave the rows, since nothing on the page reads them, and usage becomes a row of its own. Check each row family against `FaceKey`'s rule: a field is on a row when the map, hover or chrome reads it for many tasks at once. Done when a usage tick ships under 1 KB and the page looks and acts the same.

### V2, a tab is sent only what it shows (case 3, orphan replicas, the 20 ms poll)

Today every tab, hidden or not, gets every row and every chunk every agent streams; a closed tab's replica keeps a whole mirror; each link wakes every 20 ms; each hide writes every row to the tab's store. After: with no card open, no live bytes; a hidden tab is sent nothing and writes nothing, and gets one Step when shown; a relink mid-stream resends nothing; a lost statement is noticed within 5 s. Predicted gain: the steady CPU of following other agents' streams goes, and the tab stops growing with them. Cost: four contexts. Risk: the link's protocol changes, so it is offered through `/wiring`; a field left off the detail row shows blank in the card. Way back: revert the page side, and the face sends everything again.

- **T4, the card's fields go only to the card, and no row reads the clock** (face and the page's readers). `view::rows` takes no `now`: limits, holds and staleness ship as the instants they flip. The fields only the card reads move to a detail row. Done when nothing under `view::rows` reads the clock, and the page looks the same with a card open and closed.
- **T5, a tab is sent what it shows** (face and page). The tab states `Focus` on its link, with the numbering and deadline above; the face cuts rows, detail and live progress to it, and a link that states none is sent everything. A closed tab's replica links not visible and ends when its records settle. The link waits on its tab, the fold or a piece, not a 20 ms turn. Frames that arrive within one animation frame are applied together, copied once from the socket into the tab's wasm (four copies today); if that misses its budget, the link and the Mirror move to a worker and the page gets the changed keys. Live pieces carry their stream's identity and offset; the tab keeps a stream's text only while a view watches it. The face reports in `/view` what each link costs it: bytes and Steps sent, rows held, `Focus` changes, and each fold's derivation time. Done when the V2 budgets hold in the quick check with T15's faults; a relink and a brain relaunch mid-stream end with the text equal to its record; a tab hidden 8 h and shown runs no task over 50 ms (if one does, the face splits the catch-up into Steps applied one a frame); and a long-lived tab holds exactly the rows a fresh tab with the same `Focus` gets.
- **T13, hiding writes nothing** (page). The tab writes a row to its store as it changes, not every row at every hide (`tab.js`), and keeps shared rows only, never detail. The kept-worker ends when no write waits. Done when hiding writes nothing, no kept-worker runs with no write waiting, and a reload still draws from kept rows at once.
- **T15, faults on the link** (demo). A proxy in the soak between tab and brain drops, duplicates and delays frames, cuts the socket mid-Step, and freezes the page as a sleep does. Done when the quick check runs with it, and after each fault the tab holds exactly the rows a fresh tab with the same `Focus` gets.

### V3, an update costs what it changed (cases 5, 9)

Today each update redresses every node: about 70% of each refresh is page JS, and streaming with a card open costs 26 s of renderer CPU a minute. After: one task's update writes only its own DOM and marks, in under 2 ms. Predicted gain: streaming with a card open drops to a few seconds of CPU a minute. Cost: two contexts. Risk: rewriting the update path. Way back: views move one PR at a time, and one not yet moved draws as today.

- **T6, one agent's update repaints only its node and the chrome it changes** (page). Max is still discussing the framework today; T6 builds what that settles, and this is the plan if nothing else is chosen. The reactive core is `@solidjs/signals` 2.0.5, solid-js 2.0.5's core with no dependencies, bundled once into one ES module and vendored as `marked.js` is, its version in its header (an upgrade is its own PR), so the page keeps no build step. Its npm package ships 155 files, its production build alone 45 modules, so unlike the other libraries it can't be vendored byte for byte as `face-web`'s crate docs require: T6 changes that rule to say how a bundled library is made reproducibly (the command, and the package's integrity hash in its header). Solid 2.0 has no `batch`: writes wait for `flush()` or the next microtask. So once per animation frame the tab sets each changed key's signal, then calls `flush()` once. The map's stages are memos that stop where their output is equal. An effect reads in its compute half and writes the DOM or canvas in its apply half, which returns a cleanup or nothing. Time is read only through the clock's signals. A signal copied into a variable goes silently stale, and the development build reports it only inside `strictReadTracked`, so every view builder is wrapped in it. `node dev/drive.mjs up` serves the development build, whose reports (STRICT_READ_UNTRACKED, REACTIVITY_HALTED, WASTED_RECOMPUTE, HOT_SCOPE_RERUNS, GRAPH_GROWTH) go to `/report`; installed builds serve the production one. Never wrap a read in `untrack` to quiet a report. If Max wants components, `@solidjs/html` 2.0.3 gives them as tagged templates, with no build. The map's overlay and the chrome come first. Nothing is rewritten while the tab is hidden: today its DOM churns hidden too, and Blink's object heap is 89% empty pages. Done when one task's update writes only that task's DOM and marks, Blink's committed object heap stays within twice its live over an hour, the development build reports nothing over a quick check, and the V3 budgets hold for the map.
- **T7, a card opened and closed leaves nothing behind** (page). The card and the log move onto the core. What a view opens (a stream, an observer, a fetch, a context, a cache) its disposal releases. The painter's worker ends when it has no job. Done when 50 cards opened and closed bring the heap back within 2 MB, no painter's worker runs with no job, and the V3 input budgets hold.

### V4, a spawn lands where it belongs, and nothing else moves (case 1, the layout half of 10)

Today three spawns in his biggest project cost 6.7 s on a worker and +220 MB, and anything on the map can move; a boot lays out every project (9-14 s of CPU with the rest of boot). After: under 2 ms on the page's thread; only the block and those above it change, and the rest at most slide rigidly; a finish that deepens the past moves the band as one; a reload draws the viewport within 0.5 s. Predicted gain: the biggest bursts of CPU and memory go. Cost: three contexts and five minutes of Max's. Risk: the look. Way back: the spike is never merged, and T9 lands behind a switch that stays at today's look until Max himself says yes; if he says no, the fallback above, behind the same switch. Until his yes his own tab keeps today's spawn bursts; V1 has already stopped the ones the clock caused.

- **T8, the composition spike.** On a branch, never merged. The composition on T1's snapshot, with side-by-side pictures against today's for every project, and the cost and displacement of each append and each deepening of the past as the soak's work grows. T1's pin holds only the final state, so T8 makes today's layout's own baseline on his map first: the snapshot's areas laid out as they grew, append by append (`measure.mjs --early` measures a capture against an earlier one). Its result goes to the orchestrator, which puts the pictures to Max (For Max, below). Built on branch `MC-composed-spike` (`demos/composed`), its pictures and numbers in `pin-look/composed`. Today's look against the composition on his map:

  | | Today | Composed |
  |---|---|---|
  | Biggest project (1919 nodes), width × height | 701 × 22375 px | 1025 × 31608 px |
  | Work-side (187 nodes) | 1037 × 4247 px | 1336 × 5878 px |
  | graph-upright: extra width, all projects | 146 px | 46 px |
  | stagger, all | 1492 | 1312 |
  | lifelines' travel, all | 3681 px | 0 |
  | crossings, all | 2165 | 1738 |
  | unforced reach (outU), Work-side | 13 | 22 |
  | an append at 1440-1919 nodes, median / p95 | 6.3 s / 18 s, routing included | 21 / 56 ms; routing apart, 106 ms median |
  | nodes moved across by that append, median / p95 | 1328 / 1717 | 0 / 594 |
  | lifelines bent by it, p95 | 526 | 0 |

  The composition passes graph-upright's bars against today's. What it can't do: narrow the map by letting a lifeline lean round a neighbour (it is 1.3–1.5× wider), keep lines of one gap short (1.4× taller), or keep a child on its side: a newer child arriving can move an older one across its parent, a rigid slide but a long one (the p95 above; with sides dealt in turn it was 150). The data it was given: the layout input names a life, not a task, so a block is a life; chips carry no times, so the replay counts them finished; replayed nodes keep their snapshot sizes.
- **T9, integrate the composition, behind a switch.** Built once T8's ask is answered: by Max, or by the max-advocate while he is away, whose answer decides only whether this or the fallback is built meanwhile. It merges behind one switch, the page's `map` setting, whose default stays today's look until Max himself says yes; a link flips it on his own tab, so he can try it on his real map and go back. As above: incremental on the page's thread, boot and catch-up sliced, typed arrays, marks drawn for the viewport, a block's marks under one offset so a slide is one transform, the band and the view that follows it, slides that glide and keep what is under the pointer still, one memo entry per block shown. The two layouts live side by side only until his answer, and the PR that settles it deletes the loser: on yes the default flips, and the old solver, the layout workers, `kept.js` and the JSON signatures go; on no the composition and its switch go, and the fallback is built behind the same switch. From T8 it inherits: routing redone only near what changed, which the 2 ms budget needs; rows by time, which re-row the past beyond the block; and side changes, which its glides have to make readable or a rule has to keep rarer. Done when, with the switch on, the V4 budgets hold, two tabs and a reload give the same positions, and T1's measures stay within what T8's answer approved; and with it off, the page is today's, shown by T1's `compare.sh` finding every picture the same.

### V5, opening a chat costs a screenful (cases 7, 8, and streamed markdown re-rendered whole)

Today each move of a chat's head refetches its whole context (20 kept), and every tool row's details and a copy of every text block's HTML are built up front. After: a chat 100× today's longest opens in under 100 ms from under 200 KB, a new entry costs its own bytes, and memory follows the window. Predicted gain: opening and following a chat stops costing in proportion to its length. Cost: two contexts. Risk: find and copy (the table below). Way back: the window is one constant.

- **T10, a new entry costs its own bytes** (face and page). `/context/<head>` takes `before`, `after` or `around` an entry, and a limit, answering a reset as in the model. Values over a few kB come by reference when shown. Agent output never reaches a disk cache: contexts, values, `/picture` and `/image` are served `no-store`, so neither the browser's cache nor a shared one (Caddy, the tunnel) keeps them, and the page keeps what its window shows, in memory. They go out as text with `nosniff`, and are rendered only through the sanitising path (marked and DOMPurify) or as text. Done when one new entry costs its own bytes, ranges join up to the whole context, and a compacted chat resets cleanly.
- **T11, a chat of any length opens in a screenful** (face and page). Opening a chat fetches its tail page; scrolling up fetches the page before; pages more than a few screens away are dropped, each leaving a spacer of its height so the scrollbar stays true. When a page is added or dropped, the entry at the top of the view keeps its place on screen (read before, restored in the same frame), so the text under Max's eyes doesn't move. No page is dropped while it holds keyboard focus, the selection or a find match. Loaded pages are real DOM with `content-visibility: auto`, not recycled rows, so the browser's find, selection and copy across rows, tab order and screen readers keep working over what is loaded. The brain bounds each entry it serves: text over 64 KB comes as its first and last 16 KB, with the size of what is between, and bytes that aren't text as their size and a download, which find skips. A find box searches the whole chat on the brain, and a link names a place (an entry, and an offset when it points inside one); either loads the page around its entry, and inside an entry's elided middle, the 16 KB around the offset, cut by the brain at line boundaries and set into the elision with the sizes before and after it. More of the middle comes 16 KB at a time when asked for, and the whole as a download. A tool's details are built when opened, and Copy builds the same HTML from the source when clicked. The tail is followed only while Max is at the bottom, with a count of what is new. Streamed markdown re-renders its last block alone, and is announced per block, not per chunk. A command's output keeps a screenful. Done when the V5 budgets hold, including 50 pages scrolled up and back with the text under the eye still and focus and selection kept, and a 40 MB entry opening within them, with a find hit and a link in its middle shown in place.

### V6, weeks of history cost nothing (the rest of case 10)

Today a boot carries 3.1 MB, and the rows, the Hold, memory and layout grow with every task ever run. After: they grow with live and unfolded work, and work Max hasn't been shown. Predicted gain: boot and steady memory stop growing week on week. Cost: one context, and Max sees the picture first. Risk: folding away what needs him, which the rule's exceptions guard. Way back: one predicate; whole projects only, by time, is today's folding.

- **T12, finished work folds once Max has seen it** (brain and page). One rule, on the brain, applied where each link is served, on the brain's clock to the minute, waking at the next fold. Finished work, a project or a subtree inside a live one, folds 30 min after the last of its tasks was first shown to Max finished, or at once if he abandoned it. Shown means on his screen with him there: the task's node drawn finished and legible (its state mark at least 8 px) in a visible tab's viewport for 2 s while that tab has had his input within 2 min, or its card open. The page states it once per task, as a new word, `Shown(task)`, said only by a face as `Seen` is, of which the brain keeps the earliest. The rows mark which finished tasks are not yet shown, so the page states only those, and these records grow with tasks, as the tasks' own do. `Seen` can't serve: it is one brain time for the whole view, so typing in one chat would count as seeing everything that finished before it, off-screen or folded. Nor can `Focus`: it isn't stored, so each relaunch would forget what was shown and unfold it. Work not shown stays open up to a day, then folds marked as new to him until it is shown. Nothing folds while a task in it is in his queue, has a result still due to its owner (a failure included), or holds the open card, nor once he unfolded it (`Focus::unfolded`). A folded root's rows are neither derived nor sent; one summary row for it is. The page's own rule (`map.js`'s `fold`, `foldsAt` and `unfolded`) goes: the page draws what it is sent, and states what Max unfolds and what he was shown. Before building, show Max T1's snapshot with finished subtrees folded beside it unfolded (For Max, below). T1's tooling unfolds every area through the page's `unfolded` (`demos/graph-upright/face.mjs`), and its folded pictures are the page's own rule: T12 moves both onto the brain's fold and what the page states, and its data differs from the pin's by design, so `compare.sh` says so before the pictures. Done when the V6 budgets hold; nothing queued, due, or not yet shown for less than a day ever folds; and in the soak, work that finishes off-screen while Max types in another chat stays open.

### The soak

- **T14, the soak demo.** `demos/soak`, grown from `demos/app-perf`: a throwaway brain on the scripted model at ten times today's work (the snapshot's shape, growing), ten agents streaming, a chat 100× today's longest, in `harness.slice` (the long mode on the phone profile). Its quick mode runs for minutes and asserts the count budgets of the versions built so far, black-box: a long-lived tab through hides, relinks, `Focus` changes and a relaunch holds exactly the rows a fresh tab with the same `Focus` gets; a stream cut by a relink ends equal to its record; a context read by ranges equals the whole; two tabs lay out the same graph the same way. Its long mode runs for hours and reports the time and memory budgets. A `--tab` mode reads Max's own tab, read-only, for each version's before and after. Each version's PR adds its budgets. Built so far (V1's budgets, quick at today's shape, long growing to 10×, `--tab`); still to add, each with the version that needs it: the chat 100× today's longest, rows equal to a fresh tab's after hides, relinks, `Focus` changes and a relaunch, a cut stream equal to its record, ranges joining up, two tabs laying out alike, hide/show cycles in the long run, and the faults (T15).
- **T16, a real hour replayed** (demo). An hour of Max's real work, from `dev/snapshot`, redacted (text replaced with filler of the same length, names hashed, sizes and shapes kept), replayed into a throwaway brain at its own pace or faster, under the soak's assertions in its long mode. Done when it runs from a snapshot with one command and leaves no unredacted text on disk.

## Budgets

At ten times today's work (the 17 Dec work snapshot's tasks and legs ×10, ten agents streaming at once), the times on the phone profile. Each holds from its version on. "Quick" budgets are counts, asserted per PR; "long" ones are times and memory, from the long run.

| What | Budget | From | Check |
|---|---|---|---|
| Visible and idle, agents busy offscreen | no animation frames; at most one wakeup per 4 s (the keepalive), counting the page's own timers and frames: until V2 the link brings every agent's stream to every tab, so its messages are V2's budget | V1 | quick |
| Layouts | one per change to the graph; none from time alone. The soak counts a layout as a call into `layout-worker.js`; T9, which removes the workers, re-points it, ideally at a `performance.measure("layout")` the page makes | V1 | quick |
| A usage tick on the wire | < 1 KB | V1 | quick |
| Longest task, anywhere (boot, catch-up, append, update, applying a frame) | reported with its stage from V1; < 50 ms from V4 | V1, V4 | long |
| Live bytes with no card open | 0 | V2 | quick |
| A hidden tab | no bytes but pings, no writes; one Step when shown | V2 | quick |
| A model response, no card open | < 5 KB | V2 | quick |
| A relink mid-stream; a dropped, duplicated or delayed frame | no text resent; afterwards the rows equal a fresh tab's | V2 | quick |
| A `Focus` statement with no answer | shown as behind from 1 s; relinked by 5 s | V2 | quick |
| Applying what arrives, ten agents streaming and one card open | p95 < 4 ms per animation frame; none over 8 ms | V2 | long |
| One task's update | DOM written only for that task | V3 | quick |
| Page work for one task's update | < 2 ms | V3 | long |
| Input to response (open a card, type) | p95 < 100 ms | V3 | long |
| A Step's arrival to its pixels | p95 < 50 ms | V3 | long |
| 50 cards opened and closed | heap back within 2 MB of where it started | V3 | long |
| One append in the biggest project | its block and the blocks above it recomposed; others moved only rigidly, rows below a grown gap together | V4 | quick |
| A finish or compaction that deepens the past | its own block and those above it recomposed; the band moved as one transform | V4 | quick |
| One append's page work | < 2 ms | V4 | long |
| A reload | the viewport drawn within 0.5 s of CPU | V4 | long |
| Opening a chat 100× today's longest | < 200 KB fetched | V5 | quick |
| A find hit or a link inside a 40 MB entry | the hit shown in place; < 200 KB fetched | V5 | quick |
| The same chat | first screen < 100 ms after its bytes; heap grows < 10 MB wherever scrolled | V5 | long |
| A page added or dropped in the log | the text at the view's top moves < 1 px | V5 | quick |
| A week of history | adds < 10% to boot bytes, rows and memory | V6 | quick |
| 8 h at 10× | renderer footprint < 150 MB (345-390 MB today): V8 in every isolate < 40 (76-106), Blink's object heap committed < 2× live (101 for 10), malloc and PartitionAlloc < 60 together (100-130), wasm < 20 (16); its tiles and WebGL in the GPU process < 50 (52-120); each flat within 10% | V6 | long |

## What changes for Max, and how what he relies on is kept

| Today | Changes in | Kept by |
|---|---|---|
| A reload draws the map at once, from kept layouts | T9 | Kept rows still draw at once, and the viewport composes within 0.5 s. |
| Ctrl-F finds anything in an open chat | T11 | The browser's find over the loaded pages, and the chat's find box for the rest. Ctrl-F beyond the window is lost. |
| Finished projects fold 30 min after they finish; work inside a live project never folds | T12 | New: subtrees fold too, 30 min after every task in them was on his screen, finished, while he was there. What he hasn't been shown stays open up to a day, then folds marked new. Nothing queued or due folds. |
| Copying a text block keeps its formatting | T11 | Copy builds the same HTML, on click. |
| "N min ago" labels | T2 | Same text, changed at their next step instead of every second. |
| The open card streams its agent's text | T5 | The open card's task only, by offset. |
| The look of the map | T2 (leaf placement), T9 (composition), T12 (subtree folds) | Pictures against T1 before each. The composition lands behind a switch at today's look, which only his yes flips. |
| The present on one row, which moves down as the past deepens | T9 | Kept as the band. While his view is at the present, the view follows it, so live work stays still and the past moves up. |
| Unfolded projects | T12 | The page restates them on each link; lost when the tab closes, as now. |
| The liveness dot | T5 | The keepalive while visible, read as now; also shows the view behind while a statement waits. |
| A tab moves onto a new build when nothing would be lost | T5 | Kept (`reloadIfIdle`), and the same after a rollback. |

## For Max

- **The ask at T8.** Composed or today's look: pictures of every project side by side, with no recommendation, and once T9 lands, a link to try the composed one on his own tab. Predicted answer: composed, if lifelines stay straight and siblings fan out as they do now. Nothing waits on him (his rule: harness work never waits on him): while he is away, the max-advocate's answer decides only which layout is built meanwhile, either lands behind a switch at today's look, and only his own yes changes what he sees.
- **Shown before T12, his to veto.** His map with finished subtrees folded, beside it unfolded, and the rule for what counts as shown to him. Predicted answer: he keeps it, perhaps with another delay than 30 min. It ships without a switch: it was decided rather than asked, folds what he hasn't been shown only after a day and marked new, and a veto is one predicate.
- **Property tests.** The dev-loop design carries to Max the case for tests beyond end-to-end demos. Until he decides, the soak asserts the replica's invariants black-box.
- **The write-up, owed** by the orchestrator once this plan's checks end: each version as a situation in his day with its real numbers (a spawn in his biggest project: 6.7 s and +220 MB today, under 2 ms after V4), and at each version's landing, a before and after on his own tab (T14's `--tab`).

## Decided, shown rather than asked

- `Focus` rides the link and is never stored (in `crates/core` now). An earlier build's `Fact::Focus` reads as nothing, and only each face's newest is kept.
- A finished node with nothing after it sits as early as its slack allows (T2, pictured).
- The present is a band that moves as one, and the view follows it while Max is at the present (T9, pictured in T8).
- Solid's signals rather than Svelte or Vue's Vapor mode, which need a compiler and a build step the page lacks and fix only case 5, or React, which re-renders components rather than what changed. ArrayBuffers where the data is bulk numbers (the layout, blobs, node state bits), not for rows: once cut small, a row parses in microseconds. The framework is still being discussed with Max (T6).
- Finished work folds once every task in it has been on Max's screen while he was there, stated by the page as `Shown` (T12, pictured before it is built).
- Agent output never reaches a disk cache (T10). The tab's own store keeps shared rows only, as it does today.
- The log's find: the browser's over loaded pages, the brain's for the rest (T11).
- One connection per tab, not one per browser through a SharedWorker: after V2 a hidden tab costs nothing. Revisit if he keeps several tabs open.

## Not covered yet

- **Accessibility.** No non-visual equivalent of the map exists or is designed. After T9 the block tree makes an outline cheap (tasks nested as they compose, with their state); it gets its own task then. Covered meanwhile: T9's slides respect reduced motion, and T11 keeps focus, selection and screen readers working over loaded pages and announces streamed text per block.
- **The laptop's memory.** The lockups are the whole laptop running out (the cases), and outside the page: the WSL VM's 23-25 GB, and Edge's GPU process swinging 1-8 GB with the harness tab hidden too. What drives the GPU process is not yet found (Zoom's web client was in a meeting at the time); finding it needs a tab closed or hidden on purpose, which is Max's.
- **The brain's own cost.** It still derives every wanted row on each fold. T5 reports what each link costs, V6 limits derivation to wanted rows, and incremental derivation waits for Dalkaline.

## Dalkaline

Max's harness moves onto Dalkaline early 2027, and today's harness is its named anti-goal. This plan doesn't wait for it: everything is built on today's substrate. It doesn't fight the move either. `Focus` is a subscription stated as an impulse on the link (Dalkaline: a read request is an impulse folded into subscriptions; who is watching is an ordinary view). The row families are a hand-written version of the filter Dalkaline will derive. The clock enters at the edge, at a stated resolution. Live progress is never-stored impulses with positions. Contexts and values are content-addressed, so anything forgotten can be fetched again. The layout is a pure, memoised, incremental view. Left for Dalkaline: projections worked out from observed reads, incremental row derivation at the brain, and replication in place of each link's diff.
