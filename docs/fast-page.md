# Fast page

The plan for making what the page costs follow what is on Max's screen, or what just changed. On 17 Dec 2026 his tab used 400-700 MB, kept a core busy and locked up his laptop. Read this before changing what the page, the face or the link costs. Delete each part here as it lands: what is built is described in the code's docs.

The evidence: the ten cases, generalised, in https://github.com/maxeonyx/dalkaline-design/issues/1 (case numbers below are its). The code reading and the measurements are the harness tasks `a16ef10f3b3ca1ba.132277.2` and `.1`.

## The goal

- Idle, the page wakes for nothing it doesn't show.
- Its memory stays flat for days, at tens of MB of heap.
- No task runs over 50 ms on the phone profile (Chrome's 4× CPU throttle).
- A spawn joins the map within a frame, and nothing unrelated moves.
- A reload draws at once, and opening a chat costs a screenful.
- Every cost scales with what is on screen or what changed, at ten times today's work and a hundred times today's longest chat.

## The model

Designed, not built: only `attention::Focus` exists, as a type nothing uses yet.

- **Change** is the substrate's `Step` of rows, brain to tab. On the page, the Mirror's changed keys, taken once a frame, each feed the one place that draws them.
- **Demand** is `attention::Focus`: whether Max can see the face, its open card, and the folded work he opened. The tab states it on its link, with the first frame and on every change (the substrate's `Up` gains the follower's want), and it is never stored. It ends with the link, so a face that crashed, slept or closed shows Max nothing, and a relink states it afresh. The face cuts each link's rows, detail and live progress to it. Max is looking at a face while it is linked and visible. A link that states none (a tab on an older build) is sent everything, and doesn't count as Max looking.
- **Position.** A row is found by its digest, a context by entry range, a value over a few kB by reference, and a live stream by its identity (the call and its attempt) and a byte offset. Each has an answer for a position that no longer exists. A stream the face doesn't know (after a brain restart or a retry) starts again from 0, and an ended one is superseded by its record. A range from an entry the head doesn't descend from (after a compaction or a version split) is answered with the tail from the head, marked as a reset.
- **Time.** No view reads the clock. Rows are a function of the state, and what flips with time alone (a limit lifting, a reading going stale, a fold falling due) ships as the instant it flips. The brain applies its instants on its own clock, where it serves a link. The page has one clock, the only reader of the device's clock. It keeps brain time (the face stamps its clock on each link frame) and wakes once, at the earliest instant anything in view flips. Nothing aggregates "latest anything".

## The map's layout: composed, not optimised

Across, each task is a block: its legs on one vertical line, its chips beside the legs that started them, and its children's blocks beside the line in port order, packed against each other by per-row contours (Reingold-Tilford over rows). A block's arrangement is a pure function of its nodes, in ranks relative to its own top, and of its children's contours. It is memoised by that content, one entry per block shown. Edges outside the tree (joins, dependencies across families, forks from another's leg) are routed over the composed positions with today's look, redone only near what changed and drawn only in view.

Down, the rows stay as today, kept local:

- A node's rank is one below its lowest dependency. A new node has no dependents, so an append changes no other node's rank.
- The present row (every live node, one below the deepest row the past reaches) is the one deliberate global coupling. When it moves, only blocks with live or planned work recompose, so the cost follows live work.
- A finished node with slack sits by its neighbours' times. One with nothing after it sits as early as its slack allows, which is where today's layout puts it once it has been finished a while; today it drifts with the clock.
- Row heights are a per-project ruler, kept by counts per row and gap and applied when drawing. Memo keys hold ranks, never heights, so a ruler change recomposes nothing. A gap that grows moves the rows below it together.

So an append recomposes its block and the blocks above it. Everything else keeps its shape and at most slides, rigidly, as one transform. A slide glides (at once with reduced motion), and the view compensates so whatever is under the pointer or a finger stays put. Appends compose on the page's thread. Boot and a catch-up compose in slices of under 8 ms, the viewport's projects first; if the phone profile still shows a task over 50 ms, the same module runs boot and catch-up in one worker. The same graph gives the same picture on every device and every open, so nothing is kept: the layout workers, kept layouts (`kept.js`) and JSON signatures go.

| Beaten | Why |
|---|---|
| Warm-start today's solver | Still costs the whole project per change, and can move anything. |
| A fast global solver with a stability penalty | Near today's look, but an append costs more as a project grows, and each device's picture depends on when it opened. |
| Re-optimise a local window per change, as a fold kept in the store | Keeps today's objective, but needs an event order, a window rule and stored positions. **The fallback if Max turns the composed look down.** |
| Layout in the brain | Devices agree, but the brain can't measure the browser's text, and it is the uptime process. |
| Layout in the tab's wasm | Deterministic, but loses the edit-and-reload loop his look tuning ran on. It stays possible, since the layout becomes a function over typed arrays. |
| Never-move online placement; time as the y axis; force-directed | Degrades without bound; changes the rows' look he tuned; costs work every tick. |

## Versions

Each is a moment in Max's day. Each lands with its budgets in the soak demo (T14), and with a before and after on his own tab, read the way the 17 Dec measurement read it.

**V1, a tab left open costs nothing** (cases 2, 4, 6, and the clock half of 1): T0, T1, T2, T3, T14.
- Today, left open on his laptop, the tab keeps a quarter of a core busy at steady state (415 s of CPU in its first 14 min, boot included), relayouts for 13-19 s of CPU and +220 MB about every 7 min, and is sent the 1.39 MB harness row every ~20 s.
- After: no layout without a change to the graph, no frame while nothing in view moves, and a usage tick under 1 KB.
- Predicted gain: the lockups stop, if T0 confirms they are the relayout bursts. Cost: four engineer contexts. Risk: low; the leaf placement changes the look, pictured from T1. Way back: each change reverts on its own.

**V2, a tab is sent only what it shows** (case 3, orphan replicas, the 20 ms poll): T4, T5, T13.
- Today every tab, hidden or not, gets every row and every chunk every agent streams; a closed tab's replica keeps a whole mirror; each link wakes every 20 ms; each hide writes every row to the tab's store.
- After: with no card open, no live bytes; a hidden tab is sent nothing and writes nothing, and gets one Step when shown; a relink mid-stream resends nothing.
- Cost: three contexts. Risk: the link's protocol changes, so an older tab is sent everything until it reloads; a field left off the detail row shows blank in the card. Way back: revert the page side, and the face sends everything again.

**V3, an update costs what it changed** (cases 5, 9): T6, T7.
- Today each update redresses every node: about 70% of each refresh is page JS, and streaming with a card open costs 26 s of renderer CPU a minute.
- After: one task's update writes only its own DOM and marks, in under 2 ms.
- Cost: two contexts. Risk: rewriting the update path. Way back: views move one PR at a time, and one not yet moved draws as today.

**V4, a spawn lands where it belongs, and nothing else moves** (case 1, the layout half of 10): T8, Max's yes, T9.
- Today three spawns in his biggest project cost 6.7 s on a worker and +220 MB, and anything on the map can move; a boot lays out every project (9-14 s of CPU with the rest of boot).
- After: under 2 ms on the page's thread, only the block and those beside and above it slide; a reload draws the viewport within 0.5 s.
- Cost: three contexts and five minutes of Max's. Risk: the look. Way back: the spike is never merged, and if Max says no, the fallback above.

**V5, opening a chat costs a screenful** (cases 7, 8, and streamed markdown re-rendered whole): T10, T11.
- Today each move of a chat's head refetches its whole context (20 kept); every tool row's details and a copy of every text block's HTML are built up front; every stream's text is kept for the tab's life.
- After: a chat 100× today's longest opens in under 100 ms from under 200 KB, a new entry costs its own bytes, and memory follows the window.
- Cost: two contexts. Risk: find and copy (below). Way back: the window is one constant.

**V6, weeks of history cost nothing** (the rest of 10): T12.
- Today a boot carries 3.1 MB, and the rows, the Hold, memory and layout grow with every task ever run.
- After: they grow with live and unfolded work.
- Cost: one context, and Max sees the picture first. Risk: folding away what needs him, which the rule's exceptions guard. Way back: one predicate; whole projects only is today's folding.

## Budgets

At ten times today's work (the 17 Dec work snapshot's tasks and legs ×10, ten agents streaming at once) and on the phone profile. Each holds from its version on, and the soak demo checks it.

| What | Budget | From |
|---|---|---|
| Visible and idle, agents busy offscreen | no animation frames; at most one wakeup per 4 s (the keepalive) | V1 |
| Layouts | one per change to the graph; none from time alone | V1 |
| A usage tick on the wire | < 1 KB | V1 |
| Longest task, anywhere (boot, catch-up, append, update) | reported from V1 with its stage; < 50 ms from V4 | V1, V4 |
| Live bytes with no card open | 0 | V2 |
| A hidden tab | no bytes but pings, no writes; one Step when shown | V2 |
| A model response, no card open | < 5 KB | V2 |
| A relink mid-stream | 0 bytes of text resent | V2 |
| Page work for one task's update | < 2 ms; DOM written only for that task | V3 |
| Input to response (open a card, type) | p95 < 100 ms | V3 |
| A Step's arrival to its pixels | p95 < 50 ms | V3 |
| 50 cards opened and closed | heap back within 2 MB of where it started | V3 |
| One append in the biggest project | < 2 ms on the page's thread; moved: its block, the blocks beside and above it, and rows below a grown gap, each rigidly | V4 |
| A reload | the viewport drawn within 0.5 s of CPU | V4 |
| A chat 100× today's longest | first screen < 100 ms after its bytes; < 200 KB fetched; heap grows < 10 MB wherever scrolled | V5 |
| 8 h at 10× | JS heap < 30 MB and renderer memory < 150 MB, both flat within 10% (provisional until T0) | V6 |
| A week of history | adds < 10% to boot bytes, rows and memory | V6 |

## Build tasks

Each fits one engineer's context, follows the repo's process (its own clone, a PR, a reviewer), and is judged by the reviewer running the soak demo for its version. The order: T0, T1 and T14 start at once; T2 and T3 next (T2's layout change after T1); T4, then T5, then T13; T6, then T7; T8 any time after T1, then Max, then T9 after T6; T10 any time, then T11 after T7; T12 after T5, ideally after T9.

- **T0, where the memory goes.** Attribute the renderer's and the GPU process's memory, on Max's live tab and over hours of the soak, to JS heap, wasm, DOM, canvas and WebGL, the SVG masks and filters (their ±1e5 regions), decoded images and worker spikes, and record what runs when his laptop locks up. Done when each has a number and this plan says which version removes each bulk (wasm memory never shrinks, so if it is large, re-instantiating the tab's wasm after a big catch-up is one option; mask regions bounded to the view another). Read-only on his tab.
- **T1, pin the look.** `dev/snapshot` of his work data, then `demos/graph-upright`'s captures, measures and pictures of every project on today's build. Done when they reproduce from the snapshot and every later look change can be shown against them.
- **T2, quiet frames and one clock** (page). The blob loop culls before it moves anything and stops when nothing in view moves. No interval runs (`main.js`'s and `liveness.js`'s 1 s ones go): one clock module, the only reader of the device's clock, keeps brain time and wakes at the earliest instant anything in view flips. The layout's input has no clock and no `latest`, with the leaf placement above, pictured against T1. The `mandates` and `widths` caches hold only what is shown. Tasks over 50 ms are reported with their stage, and a health sample (heap, wasm memory, DOM nodes, the longest task, resyncs, link bytes, the build) goes through `/report` on hide, on show and every 10 min while visible, kept by the brain where it can be looked up by time. Done when the V1 budgets hold in the soak demo and on his tab.
- **T3, the harness row cut** (face). Outside tails leave the rows, since nothing on the page reads them, and usage becomes a row of its own. Check each row family against `FaceKey`'s rule: a field is on a row when the map, hover or chrome reads it for many tasks at once. Done when a usage tick ships under 1 KB and the page looks and acts the same.
- **T4, rows pure and cut by reader** (face and the page's readers). `view::rows` takes no `now`: limits, holds and staleness ship as the instants they flip. The fields only the card reads move to a detail row. Done when nothing under `view::rows` reads the clock, and the page looks the same with a card open and closed.
- **T5, demand on the link.** The tab states `Focus` on its link, and the face cuts rows, detail and live progress to it; a link that states none is sent everything. A closed tab's replica links not visible and ends when its records settle. The link waits on its tab, the fold or a piece, not a 20 ms turn. While hidden the keepalive is a WebSocket ping, which the browser answers without waking the page, and the brain drops a link that leaves two unanswered. The face answers each `Focus` change with a Step, empty if nothing differs, so a tab that hears nothing back relinks. Live pieces carry their stream's identity and offset, as in the model; the tab keeps a stream's text only while a view watches it. Done when the V2 budgets hold, including a relink and a brain relaunch mid-stream (the text ends equal to its record), a tab hidden 8 h and shown (no task over 50 ms; if one is, the face splits a catch-up into Steps applied one a frame), and a long-lived tab holding exactly the rows a fresh tab with the same `Focus` gets.
- **T6, a reactive core** (page). Solid's reactive primitives (signal, memo, effect, root, cleanup, batch), vendored as an ES module as `marked.js` is, so there is still no build step and an edit shows on reload (alien-signals if Solid's module drags in more). Rows become per-key signals, fed from the Mirror's changed keys once a frame in one batch; the map's stages are memos that stop where their output is equal; only effects write the DOM and canvas; time is read only through the clock. The map's overlay and the chrome first. Done when one task's update writes only that task's DOM and marks, and the V3 budgets hold for the map.
- **T7, the card and the log onto the core.** What a view opens (a stream, an observer, a fetch, a context, a cache) its disposal releases. Done when 50 cards opened and closed bring the heap back within 2 MB, and the V3 input budgets hold.
- **T8, the composition spike.** On a branch, never merged. The composition on T1's snapshot, with side-by-side pictures against today's for every project, and the cost and displacement of each append in the soak's growth. Its result goes to the orchestrator, which shows Max the pictures with no recommendation.
- **T9, integrate the composition.** Only after Max says yes to T8's pictures; if he says no, build the fallback instead. As above: incremental on the page's thread, boot and catch-up sliced, typed arrays, marks drawn for the viewport, a block's marks under one offset so a slide is one transform, slides that glide and keep what is under the pointer still, one memo entry per block shown. Delete the layout workers, `kept.js` and the JSON signatures. Done when the V4 budgets hold, two tabs and a reload give the same positions, and T1's measures stay within what Max approved in T8.
- **T10, contexts by range and values by reference** (face and page). `/context/<head>` takes `before`, `after` or `around` an entry, and a limit, answering a reset as in the model. Values over a few kB come by reference when shown. Both are served `private, max-age=31536000, immutable`, so no shared cache (Caddy, the tunnel) keeps Max's data, as text with `nosniff`, and rendered only through the sanitising path (marked and DOMPurify) or as text; `/picture` and `/image` move to `private` too. Done when one new entry costs its own bytes, ranges join up to the whole context, and a compacted chat resets cleanly.
- **T11, the log as a window** (page). Opening a chat fetches its tail page, scrolling up fetches the page before, and pages more than a few screens away are dropped. Loaded pages are real DOM with `content-visibility: auto`, not recycled rows, so the browser's find, selection and copy across rows, tab order and screen readers keep working over what is loaded. A find box searches the whole chat on the brain and loads the page around each hit; a link names an entry and loads the page around it. A tool's details are built when opened, and Copy builds the same HTML from the source when clicked. The tail is followed only while Max is at the bottom, with a count of what is new; streamed markdown re-renders its last block alone; a command's output keeps a screenful. Done when the V5 budgets hold.
- **T12, folding is demand** (brain and page). One rule, on the brain, applied where each link is served on the brain's clock, to the minute, waking at the next fold. Finished work, a project or a subtree inside a live one, folds once finished 30 min, or at once if Max abandoned it. It never folds while any task in it is in Max's queue, has a result still due to its owner (a failure included), or holds the open card below its root, nor once he unfolded it (`Focus::unfolded`). A folded root's rows are neither derived nor sent; one summary row for it is. The page's own rule (`map.js`'s `fold`, `foldsAt` and `unfolded`) goes: the page draws what it is sent, and states what Max unfolds. Before building, show Max T1's snapshot with finished subtrees folded beside it unfolded, as a decided change he can veto. Done when the V6 budgets hold, and nothing queued or due ever folds.
- **T13, kept rows per key** (page). The tab writes a row to its store as it changes, not every row at every hide (`tab.js`). Done when hiding writes nothing and a reload still draws from kept rows at once.
- **T14, the soak demo.** `demos/soak`, grown from `demos/app-perf`: a throwaway brain on the scripted model at 10× (the snapshot's shape, growing), a chat 100× today's longest, run for hours in `harness.slice` with `CPUQuota=400%`, one run at a time, on the phone profile. It reports each budget of the versions built so far, and asserts, black-box: a long-lived tab through hides, relinks, `Focus` changes and a relaunch holds exactly the rows a fresh tab with the same `Focus` gets; a stream cut by a relink ends equal to its record; a context read by ranges equals the whole; two tabs lay out the same graph the same way. A `--tab` mode reads Max's own tab, read-only, for the before and after. Each version's PR adds its budgets, and a breach fails the reviewer's verdict.

## What changes for Max, and how what he relies on is kept

| Today | Changes in | Kept by |
|---|---|---|
| A reload draws the map at once, from kept layouts | T9 | Kept rows still draw at once, and the viewport composes within 0.5 s. |
| Ctrl-F finds anything in an open chat | T11 | The browser's find over the loaded pages, and the chat's find box for the rest. Ctrl-F beyond the window is lost. |
| Just-finished work stays on the map for a while | T12 | 30 min, as projects fold today, and never while queued or due. |
| Copying a text block keeps its formatting | T11 | Copy builds the same HTML, on click. |
| "N min ago" labels | T2 | Same text, changed at their next step instead of every second. |
| The open card streams its agent's text | T5 | The open card's task only, by offset. |
| The look of the map | T2 (leaf placement), T9 (composition), T12 (subtree folds) | Pictures against T1 before each; Max's yes before T9. |
| The present on one row | T9 | Kept: the present row stays the one global row. |
| Unfolded projects | T12 | The page restates them on each link; lost when the tab closes, as now. |
| The liveness dot | T5 | The keepalive while visible, read as now. |

## Decided, shown rather than asked

- `Focus` rides the link and is never stored (in `crates/core` now; old `Fact::Focus` records read as ignored).
- A finished node with nothing after it sits as early as its slack allows (T2, pictured).
- The present row stays the one global coupling of the composed map (T9).
- Solid's primitives, vendored, rather than Svelte or Vue's Vapor mode, which need a compiler and a build step the page lacks and fix only case 5, or React, which re-renders components rather than what changed. ArrayBuffers where the data is bulk numbers (the layout, blobs, node state bits), not for rows: once cut small, a row parses in microseconds.
- Finished subtrees fold inside live projects (T12, pictured before it is built).
- Max's data is cached privately: contexts, values, images (T10).
- The log's find: the browser's over loaded pages, the brain's for the rest (T11).
- One connection per tab, not one per browser through a SharedWorker: after V2 a hidden tab costs nothing. Revisit if he keeps several tabs open.
- The replica's invariants are black-box assertions in the soak demo, not property tests, since the repo keeps no tests but end-to-end demos.

## Not covered yet

- **Accessibility.** No non-visual equivalent of the map exists or is designed. After T9 the block tree makes an outline cheap (tasks nested as they compose, with their state); it gets its own task then. T9's slides respect reduced motion; streamed text announces per block, not per chunk (T11).
- **The brain's own cost.** It still derives every wanted row on each fold. V6 limits that to wanted rows; incremental derivation waits for Dalkaline.

## Dalkaline

Max's harness moves onto Dalkaline early 2027, and today's harness is its named anti-goal. This plan doesn't wait for it: everything is built on today's substrate. It doesn't fight the move either. `Focus` is a subscription stated as an impulse on the link (Dalkaline: a read request is an impulse folded into subscriptions; who is watching is an ordinary view). The row families are a hand-written version of the filter Dalkaline will derive. The clock enters at the edge, at a stated resolution. Live progress is never-stored impulses with positions. Contexts and values are content-addressed, so anything forgotten can be fetched again. The layout is a pure, memoised, incremental view. Left for Dalkaline: projections worked out from observed reads, incremental row derivation at the brain, and replication in place of each link's diff.
