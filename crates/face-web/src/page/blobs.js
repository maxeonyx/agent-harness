// ─── Blobs: a session's spinner, as metaballs ──────────────────────────────
// A session drawn as one blob of four balls. The centre ball is the session
// itself (its role's icon); around it sit the model (the Claude mark), tool
// calls (a gear) and Max (a microphone). A chat's own spinner can offer Max
// two more, grown out of the microphone: Stop (a square) and Interrupt (a
// megaphone); `at` says which of them a tap acts on, and `hover` swells the
// one under a mouse. The one it waits on grows out of
// the centre and merges with it; going from one to another, the growth
// passes through the centre. Each piece of data sends a soft disk out from
// behind the active ball, at most one each 0.2 s; compactions are dots on a
// track round the blob's edge. A hollow blob, what a task will be once
// the work it waits on is in, has no fill and its outline dashed, in its
// state's colour: DASHES dashes clockwise from twelve o'clock, each an equal
// share of the outline's length, so they stretch as it grows and none
// comes or goes.
//
// Every blob of a layer is drawn in one pass: one WebGL canvas, and one
// instanced square per blob whose fragment shader computes the field per
// pixel. Everything in a blob is sized in its own units, so a blob of any
// size is a scaled copy of every other; below DETAIL css px its icons
// and dots go, and it is just a blob in its state's colour. Its
// outline is never thinner than a css px, so a small stuck blob still shows
// red. While Max dictates, the microphone ball swells with his voice, its
// icon is a recording dot, and a ring pulses out from it. The blobs' state
// is struct-of-arrays in typed arrays, and nothing is allocated per
// frame. Only the compaction dots and the dashes need the CPU: marching
// squares traces the track or the outline, and a draw each puts a dot or a
// dash's segment per quad. A blob
// off its canvas is neither animated nor drawn; the blobs are drawn only as
// often as their liveness moves a css px (a streaming 64 px blob about 7
// times a second, at most 20) or a spring half of one, every frame at its
// fastest and less and less as it settles; and while every blob shown is
// still and its springs at rest, nothing runs at all.
//
// A layer draws again only once what it shows has changed by more than
// the eye can see: a ball, a turn or the box moved STEP device px, a colour
// half a level, or anything else at all. So a wobble, a fraction of a pixel
// a frame, is drawn a few times a second, and each draw costs the page a
// commit; a blob is traced again only once its balls have moved STEP.
// While Max dictates, his voice moves the blob 30 times a second.
//
//   const s = session();               what one session is doing
//   const blobs = layer(host);         null without WebGL2
//   const box = blobs.add(56, s);      an empty box the canvas draws a blob in
//   s.set("streaming"); s.packet();    and the blob follows
//   s.offer(["stop"]);                 Max's controls it shows
//   s.dress("engineer", false, 2);     its mark, whether hollow, its dots
//   s.scaled(96 / 128);                what its host's transform scales it by
//   blobs.at(box, x, y);               the ball a tap at a client point acts on
//   blobs.hover(box, "centre");        the ball a mouse is on, or null
//
// The canvas fills `host`, so whatever moves `host` (a scroll, a sticky
// position) moves the blobs with it on the compositor. Each blob is drawn
// in its box as laid out, transforms included: scaling a box scales its
// blob, and `moved()` says a box changed. The blob is centred in its box:
// the box of its balls as its state sets them, wherever its big ball is.
//
// A map draws in the world instead, through a camera, and reads no boxes:
//
//   blobs.camera(x, y, k);             screen = (x, y) + world * k
//   const b = blobs.put(64, s);        a blob in a 64 px box, at k = 1,
//   b.at(wx, wy); b.hide(true);        centred on a point of the world
//   blobs.marks(m, n);                 n plain marks under the blobs (MARK)
//   blobs.cover({ l, t, r, b });       a rect of `host` something opaque hides
//
// A blob wholly under the cover is not drawn, as one off the canvas is not;
// with nothing changed, the canvas is left as it was, so the browser has no
// new frame of it to take.
//
// `onFrame(step)` runs `step(now)` at the start of each frame, before any
// layer draws, while it returns true: a camera moved there is drawn in the
// same frame.

// Colours: [fill, edge, icon] per state; the whole blob takes the state's,
// as base.css names them: Max's turn orange, an agent at work (or its
// background work) blue, waiting on other agents purple, done green (failed red, an
// agent's or an abandoned one faint), paused grey, stuck red.
const C = { ink: [20, 20, 19], paper: [250, 249, 245], yours: [212, 105, 28], working: [58, 109, 176], others: [139, 90, 166],
  green: [79, 138, 85], red: [179, 53, 44], faint: [161, 159, 150] };
const tint = (c, k) => C.paper.map((p, i) => p + (c[i] - p) * k);

// The balls, in field units (a blob's box spans -SPAN..SPAN). Satellites sit
// at fixed angles: the model at twelve o'clock, tools at four, Max at eight.
const SATS = { model: -Math.PI / 2, tools: Math.PI / 6, max: 5 * Math.PI / 6 };
const SAT_KEYS = Object.keys(SATS), SAT_ANG = SAT_KEYS.map((k) => SATS[k]);
// Max's controls: the microphone, offered, is at least CONTROL.mic and
// shows its icon whatever the state; Stop and Interrupt sit at fixed angles
// from it, up and down its left, each CONTROL.r while offered and 0
// otherwise, its gap to the microphone wide enough to show a neck and
// narrow enough to stay joined (see below). Shrunk by its host, each of
// these three is still at least CONTROL.px css px in radius as shown.
const CONTROLS = { stop: Math.PI * 225 / 180, interrupt: Math.PI * 145 / 180 };
const CONTROL = { r: .34, mic: .28, g: .06, px: 12 };
// Every ball but the centre: the satellites, then the controls.
const BALLS = [...SAT_KEYS, ...Object.keys(CONTROLS)], NS = BALLS.length, MIC = SAT_KEYS.indexOf("max");
const SPAN = 1.45;

// Joined or apart. A satellite sits at the centre's radius plus its own plus
// a gap: the distance between their circles. Two circles a gap g apart meet,
// under the smooth minimum, at g/2 - K/4 midway between them, so they join
// while g < K/2. The neck thins as g nears that: it stays at least half the
// smaller ball's diameter while g <= .03. So a joined satellite's gap is at
// most .03 - WOB, and its wobble moves only the gap, by WOB; nothing else
// does, and the gap's spring never overshoots. Every satellite stays joined,
// except while starting: there each one buds off the centre, pinches off and
// fades.
const WOB = .025;
const IDLE = { r: .17, g: 0 }, ACTIVE = { r: .42, g: -.05 };

// A state: which ball is active, the centre's radius, the idle satellites'
// gap if not IDLE's, and its colours. A `still` state waits on something
// outside the agent: its blob does not wobble, and settles. Any other has
// a `pace`: how fast its liveness moves, in blob units a second, which
// sets how often it is drawn (PACE_PX): the tips of the model's mark as it
// spins (streaming), of the gear's teeth on average (tools), the first
// token's swell, or the balls budding or circling; a blob that only wobbles
// (.036 a second at most) takes .15, so its sub-pixel wobble is still drawn
// in quarter-pixel steps. A `bare` one
// shows no idle icons. Paused, a task rests in the brain: the brain's
// shape, grey, still and bare. Loading, the page has yet to read what a
// chat holds: grey and bare, its balls circling the centre.
export const STATES = {
  first:     { active: "model", centre: .3, pace: .3, col: [C.working, C.working, C.paper] },
  streaming: { active: "model", centre: .3, pace: .34, col: [C.working, C.working, C.paper] },
  brain:     { active: "centre", centre: .54, gap: -.15, pace: .15, col: [C.working, C.working, C.paper] },
  tools:     { active: "tools", centre: .3, pace: .42, col: [C.working, C.working, C.paper] },
  listening: { active: "tools", centre: .34, size: .32, pace: .15, col: [C.working, C.working, C.paper] },
  children:  { active: "tools", centre: .34, size: .32, pace: .15, col: [C.others, C.others, C.paper] },
  max:       { active: "max", centre: .3, still: true, col: [C.yours, C.yours, C.paper] },
  held:      { active: "model", centre: .32, size: .36, still: true, col: [tint(C.red, .12), C.red, C.red] },
  starting:  { active: null, centre: .4, pace: 1, col: [C.working, C.working, C.paper] },
  loading:   { active: null, centre: .4, bare: true, pace: 1.3, col: [C.faint, C.faint, C.paper] },
  paused:    { active: "centre", centre: .54, gap: -.15, still: true, bare: true, col: [[233, 229, 217], C.faint, C.ink] },
  done:      { active: null, centre: .48, merged: true, still: true, col: [C.green, C.green, C.paper] },
  failed:    { active: null, centre: .48, merged: true, still: true, col: [C.red, C.red, C.paper] },
  ended:     { active: null, centre: .48, merged: true, still: true, col: [C.faint, C.faint, C.paper] },
};
const satOf = (s) => (STATES[s].active in SATS ? STATES[s].active : null);
// Satellite k's radius and gap as state st sets them.
const satR = (st, k) => (st.active === SAT_KEYS[k] ? st.size || ACTIVE.r : st.merged ? .12 : IDLE.r);
const satG = (st, k) => (st.active === SAT_KEYS[k] ? ACTIVE.g : st.merged ? -.45 : st.gap ?? IDLE.g);
// Each state's hollow colours: no fill, and its icons and mark its edge's.
// And where its balls' box is centred, in blob units: a starting blob's
// satellites bud and fade, so only its centre counts.
for (const [name, st] of Object.entries(STATES)) {
  st.hollowCol = [C.paper, st.col[1], st.col[1]];
  let x0 = -st.centre, x1 = st.centre, y0 = -st.centre, y1 = st.centre;
  if (name !== "starting") for (let k = 0; k < 3; k++) {
    const r = satR(st, k), d = st.centre + r + satG(st, k), x = Math.cos(SAT_ANG[k]) * d, y = Math.sin(SAT_ANG[k]) * d;
    x0 = Math.min(x0, x - r); x1 = Math.max(x1, x + r); y0 = Math.min(y0, y - r); y1 = Math.max(y1, y + r);
  }
  st.mid = [(x0 + x1) / 2, (y0 + y1) / 2];
}

// A session: its state, when its last packet came, its compactions, its
// mark and whether it is hollow, shared by every blob of it. The mark is
// what its centre shows: a role's name shows that role's icon (ROLE), and
// any other text shows as it is, a letter or a number. Going
// from one satellite straight to another, it shows the brain for a moment,
// so the growth passes through the centre; `jump` goes straight there, for
// a blob now showing another session. In a still state its blob settles and stops moving; while Max
// dictates, `voice` is his level from 0 to 1 (null when he is not
// dictating), since `heard`. `offers` holds the controls it shows, and
// `scale` what its host's transform shrinks it by, so they stay legible.
export function session(state = "starting") {
  return { state, since: performance.now(), via: 0, pips: 0, mark: "?", hollow: false, lastPacket: 0, woke: -Infinity, voice: null, heard: 0, offers: new Set(), scale: 1,
    scaled(k) { if (k !== this.scale) { this.scale = k; wake(this); } },
    offer(controls) {
      if (controls.length === this.offers.size && controls.every((c) => this.offers.has(c))) return;
      this.offers = new Set(controls); wake(this);
    },
    dress(mark, hollow, pips) {
      if (mark === this.mark && hollow === this.hollow && pips === this.pips) return;
      this.mark = mark; this.hollow = hollow; this.pips = pips; wake(this);
    },
    shown(now) { return now < this.via ? "brain" : this.state; },
    set(next, jump = false) {
      if (next === this.state && !jump) return;
      const now = performance.now(), a = satOf(this.shown(now)), b = satOf(next);
      this.via = !jump && a && b && a !== b ? now + 260 : 0;
      this.state = next; this.since = now;
      wake(this);
    },
    hear(level) {
      if (this.voice === null) this.heard = performance.now();
      this.voice = level; wake(this);
    },
    // Packets can come faster than frames: one wakes the loop only as
    // often as a disk may start, and the loop runs while a disk is out.
    packet() {
      const now = this.lastPacket = performance.now();
      if (now - this.woke >= DISK_GAP) { this.woke = now; wake(this); }
    },
    // How fast its blob moves once its springs are at rest, in blob units
    // a second: its state's pace, or a disk's; 0 while it is still.
    pace(now) {
      const p = STATES[this.state].pace ?? 0;
      return now - this.lastPacket < DISK_MS ? Math.max(p, DISK_PACE) : p;
    } };
}

// Icons, 24x24, as Path2D. The Claude mark is Anthropic's (via Simple Icons);
// the gear, microphone and megaphone are Lucide's (ISC).
export const ICON = {
  model: { fill: true, path: "m4.7144 15.9555 4.7174-2.6471.079-.2307-.079-.1275h-.2307l-.7893-.0486-2.6956-.0729-2.3375-.0971-2.2646-.1214-.5707-.1215-.5343-.7042.0546-.3522.4797-.3218.686.0608 1.5179.1032 2.2767.1578 1.6514.0972 2.4468.255h.3886l.0546-.1579-.1336-.0971-.1032-.0972L6.973 9.8356l-2.55-1.6879-1.3356-.9714-.7225-.4918-.3643-.4614-.1578-1.0078.6557-.7225.8803.0607.2246.0607.8925.686 1.9064 1.4754 2.4893 1.8336.3643.3035.1457-.1032.0182-.0728-.164-.2733-1.3539-2.4467-1.445-2.4893-.6435-1.032-.17-.6194c-.0607-.255-.1032-.4674-.1032-.7285L6.287.1335 6.6997 0l.9957.1336.419.3642.6192 1.4147 1.0018 2.2282 1.5543 3.0296.4553.8985.2429.8318.091.255h.1579v-.1457l.1275-1.706.2368-2.0947.2307-2.6957.0789-.7589.3764-.9107.7468-.4918.5828.2793.4797.686-.0668.4433-.2853 1.8517-.5586 2.9021-.3643 1.9429h.2125l.2429-.2429.9835-1.3053 1.6514-2.0643.7286-.8196.85-.9046.5464-.4311h1.0321l.759 1.1293-.34 1.1657-1.0625 1.3478-.8804 1.1414-1.2628 1.7-.7893 1.36.0729.1093.1882-.0183 2.8535-.607 1.5421-.2794 1.8396-.3157.8318.3886.091.3946-.3278.8075-1.967.4857-2.3072.4614-3.4364.8136-.0425.0304.0486.0607 1.5482.1457.6618.0364h1.621l3.0175.2247.7892.522.4736.6376-.079.4857-1.2142.6193-1.6393-.3886-3.825-.9107-1.3113-.3279h-.1822v.1093l1.0929 1.0686 2.0035 1.8092 2.5075 2.3314.1275.5768-.3218.4554-.34-.0486-2.2039-1.6575-.85-.7468-1.9246-1.621h-.1275v.17l.4432.6496 2.3436 3.5214.1214 1.0807-.17.3521-.6071.2125-.6679-.1214-1.3721-1.9246L14.38 17.959l-1.1414-1.9428-.1397.079-.674 7.2552-.3156.3703-.7286.2793-.6071-.4614-.3218-.7468.3218-1.4753.3886-1.9246.3157-1.53.2853-1.9004.17-.6314-.0121-.0425-.1397.0182-1.4328 1.9672-2.1796 2.9446-1.7243 1.8456-.4128.164-.7164-.3704.0667-.6618.4008-.5889 2.386-3.0357 1.4389-1.882.929-1.0868-.0062-.1579h-.0546l-6.3385 4.1164-1.1293.1457-.4857-.4554.0608-.7467.2307-.2429 1.9064-1.3114Z" },
  tools: { fill: false, path: "M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0" },
  max: { fill: false, path: "M12 19v3M19 10v2a7 7 0 0 1-14 0v-2M9 5a3 3 0 0 1 6 0v7a3 3 0 0 1-6 0z" },
  dictating: { fill: true, path: "M12 5a7 7 0 1 1 0 14 7 7 0 1 1 0-14z" },
  stopLoop: { fill: true, path: "M7 5h10a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z" },
  interrupt: { fill: false, path: "m3 11 18-5v12L3 14v-3zM11.6 16.8a3 3 0 1 1-5.8-1.6" },
};
// What a hovered centre shows instead of its mark: Lucide's arrow-down (ISC),
// drawn as a role's icon is.
const BOTTOM = { fill: false, path: "M12 5v14M19 12l-7 7-7-7" };
// The roles' icons, for the centre ball, in the same 24x24 frame and stroke:
// Lucide 1.92's (ISC) message-circle, code-xml, drafting-compass, network,
// globe and scale. Every browser role is the globe: which profile it is in
// is in its name, and no mark that small could say it.
const GLOBE = { fill: false, path: "M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20M2 12h20" };
export const ROLE = {
  chat: { fill: false, path: "M2.992 16.342a2 2 0 0 1 .094 1.167l-1.065 3.29a1 1 0 0 0 1.236 1.168l3.413-.998a2 2 0 0 1 1.099.092 10 10 0 1 0-4.777-4.719" },
  engineer: { fill: false, path: "M18 16l4-4-4-4M6 8l-4 4 4 4M14.5 4l-5 16" },
  designer: { fill: false, path: "M12.99 6.74l1.93 3.44M19.136 12a10 10 0 0 1-14.271 0M21 21l-2.16-3.84M3 21l8.02-14.26M14 5a2 2 0 1 1-4 0 2 2 0 0 1 4 0" },
  orchestrator: { fill: false, path: "M17 16h4a1 1 0 0 1 1 1v4a1 1 0 0 1-1 1h-4a1 1 0 0 1-1-1v-4a1 1 0 0 1 1-1zM3 16h4a1 1 0 0 1 1 1v4a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1v-4a1 1 0 0 1 1-1zM10 2h4a1 1 0 0 1 1 1v4a1 1 0 0 1-1 1h-4a1 1 0 0 1-1-1V3a1 1 0 0 1 1-1zM5 16v-3a1 1 0 0 1 1-1h12a1 1 0 0 1 1 1v3M12 12V8" },
  browser: GLOBE, "browser-max": GLOBE, "browser-kibra": GLOBE,
  "max-advocate": { fill: false, path: "M12 3v18M19 8l3 8a5 5 0 0 1-6 0zV7M3 7h1a17 17 0 0 0 8-2 17 17 0 0 0 8 2h1M5 8l3 8a5 5 0 0 1-6 0zV7M7 21h10" },
};

const clamp = (x, lo, hi) => Math.min(hi, Math.max(lo, x));
const K = .22; // the smooth minimum's reach: balls closer than this melt together
const DISKS = 8, DISK_MS = 1400, DISK_GAP = 200; // at most one disk per 0.2 s
const DISK_PACE = .73; // a disk's edge as it leaves its ball, in blob units a second
// How far, in css px, the fastest motion in view goes between the frames
// of blobs whose springs are at rest: less smooth than every frame, for a
// fraction of the frames. And the fewest ms between those frames: at most
// 20 a second, where a card's 128 px spinner, by the pixel, takes 32 while
// it sends out disks.
const PACE_PX = 1, PACE_MS = 50;
// How far a spring moves between frames, in css px, and a colour on its way,
// in levels: a frame costs the browser the same however little moved, and a
// spring spends most of its time in the last pixel.
const SPRING_PX = .5, FADE = 3, FADE_S = .18;
const INST = 56; // floats per blob instance: 14 vec4
// What change in an instance's float is drawn: in device px, any above
// STEP (the box's place and size, and in blob units the balls, the mark
// and the quad's reach); a colour, above half a level; a turn, its arc on
// its ball above STEP; anything else, any change.
const STEP = .25, PX = 1, UNITS = 2, COLOUR = 3, TURN = 4;
const KIND = new Uint8Array(INST);
for (const k of [0, 1, 2]) KIND[k] = PX;
for (const k of [4, 7, 8, 9, 10, 12, 13, 14, 16, 17, 18, 47, 48, 49, 50, 52, 53, 54]) KIND[k] = UNITS;
for (const k of [20, 21, 22, 24, 25, 26, 28, 29, 30, 32, 33, 34]) KIND[k] = COLOUR;
KIND[23] = KIND[27] = TURN; // the model's turn, on its ball's radius (10); the gear's (14)
// In blob units: the outline's width (1.3 px on a 64 px blob), and a
// compaction dot's radius. A hollow blob's outline is DASHES dashes, each
// drawn on DUTY of its share.
const EDGE = 1.3 * 2 * SPAN / 64, DOT = .05, DASHES = 16, DUTY = .55;
// A role's icon is drawn on ROLE_R times the centre's radius, in a ROLE_W
// stroke (a satellite's is 2), so it reads as plainly as a letter there:
// at a satellite's size and stroke it was fainter. A text is drawn TEXT px
// high in its cell and on a radius TEXT_R times the centre's, so its em is
// 1.4 times that radius and its middle .05 of it below the centre.
const TEXT = 80, TEXT_R = 1.4 / 1.15 * 96 / TEXT, ROLE_R = 1.3, ROLE_W = 2.75;
// Below DETAIL css px a blob has no icons, mark or dots: they pop out
// rather than fade, so none lingers faint.
const DETAIL = 32;
// While Max dictates: how much his loudest voice adds to the microphone
// ball's radius, and how often a ring pulses out from it, in ms.
// And how often a blob he dictates to is drawn, in ms: his voice keeps its
// springs moving, which would draw it every frame for as long as he talks.
const VOICE = .12, RING_MS = 1400, VOICE_MS = 1000 / 30;
// What a tap does where. The balls a tap acts on are the centre and the
// controls offered. Each ball's cell is the points of least power to it
// (distance squared less radius squared), so cells meet in straight walls;
// a ball no tap acts on gives its cell to the centre. A tap lands on the
// blob within HIT.margin css px of its outline, or within a finger's HIT.min
// px across of the middle of a ball it acts on. The ball under a mouse
// swells by SWELL css px as shown, the centre then shows BOTTOM, and the
// walls are drawn.
const HIT = { margin: 6, min: 44 }, SWELL = 5;
// A mark: centre x, y, radius and ring width in world px; fill, then ring,
// as straight rgba 0-1; and how many dashes its ring has (0: solid).
export const MARK = 16;

// ─── The atlas, shared by every layer ──────────────────────────────────────
// Signed distance fields of the icons and the marks' texts, in 128 px cells,
// 8 to a row. A cell is drawn on a 2D canvas and turned into distances by the
// Felzenszwalb transform, with the edge pixels' coverage kept as sub-pixel
// distance (as Mapbox's tiny-sdf does). Each layer uploads it when it grows.
const CELL = 128, COLS = 8, glyphs = new Map(); // an icon or a text: its cell
let atlas = new Float32Array(0), atlasRows = 0, atlasVersion = 0;
let pen = null; // the canvas each cell is drawn on
function addCell(draw, n = glyphs.size) {
  const row = Math.floor(n / COLS);
  if (row >= atlasRows) {
    const grown = new Float32Array(COLS * CELL * CELL * (row + 1)).fill(1e3);
    grown.set(atlas); atlas = grown; atlasRows = row + 1;
  }
  pen ??= document.createElement("canvas").getContext("2d", { willReadFrequently: true });
  pen.canvas.width = pen.canvas.height = CELL; // cleared, its state as new
  draw(pen);
  const a = pen.getImageData(0, 0, CELL, CELL).data, N = CELL * CELL, out = new Float64Array(N), inn = new Float64Array(N);
  for (let j = 0; j < N; j++) {
    const v = a[4 * j + 3] / 255, e = v - .5;
    out[j] = v === 0 ? FAR : e < 0 ? e * e : 0;
    inn[j] = v === 1 ? FAR : e > 0 ? e * e : 0;
  }
  edt(out); edt(inn);
  const x0 = (n % COLS) * CELL, y0 = row * CELL;
  for (let y = 0; y < CELL; y++) for (let x = 0; x < CELL; x++) {
    const j = y * CELL + x;
    atlas[(y0 + y) * COLS * CELL + x0 + x] = Math.sqrt(out[j]) - Math.sqrt(inn[j]);
  }
  atlasVersion++;
  return n;
}
// Squared Euclidean distance transform, in place, of a CELL x CELL grid: its
// columns, then its rows, each the lowest of the parabolas standing on its
// points, but for those FAR from anything.
const FAR = 1e20, eF = new Float64Array(CELL), eV = new Int32Array(CELL), eZ = new Float64Array(CELL + 1);
function edt(grid) {
  for (const [step, next] of [[CELL, 1], [1, CELL]]) for (let a = 0; a < CELL; a++) {
    const o = a * next;
    let k = -1;
    for (let q = 0; q < CELL; q++) {
      const f = eF[q] = grid[o + q * step];
      if (f === FAR) continue;
      let s = -FAR;
      while (k >= 0 && (s = (f - eF[eV[k]] + q * q - eV[k] * eV[k]) / (2 * (q - eV[k]))) <= eZ[k]) k--;
      eV[++k] = q; eZ[k] = k ? s : -FAR;
    }
    if (k < 0) continue;
    eZ[k + 1] = FAR;
    for (let q = 0, j = 0; q < CELL; q++) { while (eZ[j + 1] < q) j++; grid[o + q * step] = (q - eV[j]) ** 2 + eF[eV[j]]; }
  }
}
// The satellites' icons take the first cells, in ICON's order; a mark gets
// its cell when first shown.
// Roles that share an icon share its cell.
const SATELLITES = Object.values(ICON);
function glyph(mark) {
  for (let k = glyphs.size; k < SATELLITES.length; k++) cellOf(SATELLITES[k]);
  return cellOf(isRole(mark) ? ROLE[mark] : mark);
}
function cellOf(key) {
  if (!glyphs.has(key)) glyphs.set(key, addCell(typeof key === "string" ? text(key, serif()) : drawIcon(key, SATELLITES.includes(key) ? 2 : ROLE_W)));
  return glyphs.get(key);
}
const isRole = (mark) => typeof mark === "string" && Object.hasOwn(ROLE, mark);
const drawIcon = (ic, stroke) => (g) => {
  const path = new Path2D(ic.path);
  g.setTransform(4, 0, 0, 4, 16, 16);
  if (ic.fill) g.fill(path);
  else { g.lineWidth = stroke; g.lineCap = g.lineJoin = "round"; g.stroke(path); }
};
// Every icon is drawn while the page loads, a task each (some 5 ms), so the
// first frame of the map, which needs most of them, doesn't draw them all.
for (const ic of [...SATELLITES, ...Object.values(ROLE)]) setTimeout(() => cellOf(ic));
// Read once: asked in a frame, it has the browser restyle the page there.
let face = null;
const serif = () => face ??= getComputedStyle(document.body).getPropertyValue("--serif");
const text = (t, face) => (g) => {
  g.font = `600 ${TEXT}px ${face}`;
  g.textAlign = "center"; g.textBaseline = "middle";
  g.fillText(t, CELL / 2, CELL / 2 + TEXT * .05 / 1.4);
};
// A face of the texts' that arrives after they were drawn draws them
// again, in their cells. Any other face changes nothing here.
document.fonts.addEventListener("loadingdone", (e) => {
  const families = serif().split(",").map((f) => f.trim().replace(/^["']|["']$/g, ""));
  if (!e.fontfaces.some((f) => families.includes(f.family.replace(/^["']|["']$/g, "")))) return;
  for (const [k, n] of glyphs) if (typeof k === "string") addCell(text(k, serif()), n);
  wake();
});

// ─── The shaders ───────────────────────────────────────────────────────────
const BLOB_VS = `#version 300 es
layout(location = 0) in vec2 corner;
${[...Array(INST / 4)].map((_, k) => `layout(location = ${k + 1}) in vec4 a${k};`).join("\n")}
uniform vec2 view;
out vec2 p;
${[...Array(INST / 4)].map((_, k) => `flat out vec4 v${k};`).join("\n")}
void main() {
  vec2 dev = a0.xy + (.5 + (corner - .5) * a11.w) * a0.z;
  gl_Position = vec4(dev.x / view.x * 2. - 1., 1. - dev.y / view.y * 2., 0., 1.);
  p = (corner * 2. - 1.) * ${SPAN} * a11.w;
  ${[...Array(INST / 4)].map((_, k) => `v${k} = a${k};`).join(" ")}
}`;
// v0: device x, y, size, device px per css px. v1: centre radius, active
// ball (0 centre, 1-3 a satellite), the mark's cell, and the radius it is
// drawn on, as a satellite's icon is on its ball's. v2-v4: the
// satellites' x, y, r and icon alpha. v5-v7: fill, edge and icon colours,
// with the model's and gear's turns and the ring's age, 0-1 (0: no ring,
// and the microphone, not the recording dot). v8: the mark's colour and alpha.
// v9-v10: the disks' ages, 0-1, or -1. v11: the fill's and the outline's
// alpha (a hollow blob's dashes are drawn apart), 1 if the microphone
// is offered (its icon then in the icon colour) plus 2 if the walls are
// drawn, and how far past its box
// its balls reach, so its quad grows to hold them (1: within). v12-v13: Stop's and
// Interrupt's x, y, r and icon alpha. Only a layer drawing walls draws with
// the program that has them (`walls`), so no other blob pays for them.
const blobFs = (walls) => `#version 300 es
precision highp float;
in vec2 p;
${[...Array(INST / 4)].map((_, k) => `flat in vec4 v${k};`).join("\n")}
uniform sampler2D atlas;
uniform vec2 atlasSize;
out vec4 o;
const float K = ${K}, CELL = ${CELL}., COLS = ${COLS}.;
float smin(float f, vec3 b) {
  if (b.z < .005) return f;
  float d = length(p - b.xy) - b.z, h = max(K - abs(f - d), 0.) / K;
  return min(f, d) - h * h * K * .25;
}
vec4 over(vec4 dst, vec3 c, float a) { return vec4(c * a, a) + dst * (1. - a); }
// Signed distance, in atlas pixels, at q in a cell's pixels: past the cell's
// edge, the edge's plus how far past it. An icon on a ball springing out of
// nothing is smaller than a pixel, so its edge's alone would be inside a
// pixel of its ink everywhere, and fill the blob's whole box with it.
float sdf(float cell, vec2 q) {
  vec2 e = clamp(q, .5, CELL - .5);
  return texture(atlas, (vec2(mod(cell, COLS), floor(cell / COLS)) * CELL + e) / atlasSize).r + distance(q, e);
}
vec4 disk(vec4 c, vec3 src, float age, float unit) {
  if (age < 0.) return c;
  float e = 1. - pow(1. - age, 3.), d = (length(p - src.xy) - src.z - .34 * e) * unit;
  return over(c, v6.rgb, .14 * pow(1. - age, 1.6) * clamp(.5 - d, 0., 1.));
}
vec4 ring(vec4 c, vec3 b, float age, float unit) {
  if (age <= 0.) return c;
  float d = (length(p - b.xy) - b.z - .18 * (1. - pow(1. - age, 2.))) * unit;
  return over(c, v6.rgb, .7 * (1. - age) * clamp(max(${EDGE} * unit, v0.w) + .5 - abs(d), 0., 1.));
}
// The walls between what taps act on (HIT), inside the blob, in its fill
// darkened: from the distance to the nearest wall of p's cell that parts it
// from another action's.
vec4 walls(vec4 c, float fpx, float unit) {
  vec3 b[6] = vec3[6](vec3(0., 0., v1.x), v2.xyz, v3.xyz, v4.xyz, v12.xyz, v13.xyz);
  int act[6] = int[6](0, 0, 0, mod(v11.z, 2.) > .5 ? 1 : 0, 2, 3), own = 0;
  float pw[6], d = 1e3;
  for (int k = 0; k < 6; k++) {
    vec2 q = p - b[k].xy;
    pw[k] = b[k].z < .005 ? 1e6 : dot(q, q) - b[k].z * b[k].z;
    if (pw[k] < pw[own]) own = k;
  }
  for (int k = 0; k < 6; k++)
    if (act[k] != act[own] && pw[k] < 1e6) d = min(d, (pw[k] - pw[own]) / (2. * length(b[k].xy - b[own].xy)));
  return over(c, v5.rgb * .6, clamp(max(${EDGE} * unit, v0.w) * .5 + .5 - d * unit, 0., 1.) * clamp(.5 - fpx, 0., 1.));
}
// An icon, 24 units square, centred on its ball and turned by a; the atlas
// holds it at 4 px a unit with a 4-unit margin, as the distance from its
// fill or its 2-unit stroke.
vec4 icon(vec4 c, vec4 b, float a, float cell, vec3 col, float unit) {
  if (b.w <= 0. || b.z < .005) return c;
  float s = b.z * 1.15 / 24., cs = cos(a), sn = sin(a);
  vec2 q = mat2(cs, -sn, sn, cs) * (p - b.xy) / s + 12.;
  float d = sdf(cell, (q + 4.) * 4.) / 4.;
  return over(c, col, b.w * clamp(.5 - d * s * unit, 0., 1.));
}
void main() {
  float unit = v0.z / ${2 * SPAN};
  float f = smin(smin(smin(smin(smin(length(p) - v1.x, v2.xyz), v3.xyz), v4.xyz), v12.xyz), v13.xyz);
  float fpx = f / max(length(vec2(dFdx(f), dFdy(f))), 1e-6); // device px

  int act = int(v1.y);
  vec3 src = act == 1 ? v2.xyz : act == 2 ? v3.xyz : act == 3 ? v4.xyz : vec3(0., 0., v1.x);
  vec4 c = vec4(0.);
  c = disk(c, src, v9.x, unit); c = disk(c, src, v9.y, unit); c = disk(c, src, v9.z, unit); c = disk(c, src, v9.w, unit);
  c = disk(c, src, v10.x, unit); c = disk(c, src, v10.y, unit); c = disk(c, src, v10.z, unit); c = disk(c, src, v10.w, unit);
  c = ring(c, v4.xyz, v7.w, unit);

  c = over(c, v5.rgb, v11.x * clamp(.5 - fpx, 0., 1.));
  c = over(c, v6.rgb, v11.y * clamp(max(${EDGE} * unit, v0.w) * .5 + .5 - abs(fpx), 0., 1.));
  ${walls ? "if (v11.z > 1.5) c = walls(c, fpx, unit);" : ""}

  c = icon(c, v2, v5.w, 0., act == 1 ? v7.rgb : v6.rgb, unit);
  c = icon(c, v3, v6.w, 1., act == 2 ? v7.rgb : v6.rgb, unit);
  c = icon(c, v4, 0., v7.w > 0. ? 3. : 2., act == 3 || mod(v11.z, 2.) > .5 ? v7.rgb : v6.rgb, unit);
  c = icon(c, v12, 0., 4., v7.rgb, unit);
  c = icon(c, v13, 0., 5., v7.rgb, unit);
  o = icon(c, vec4(0., 0., v1.w, v8.w), 0., v1.z, v8.rgb, unit);
}`;
const DOT_VS = `#version 300 es
layout(location = 0) in vec2 corner;
layout(location = 1) in vec4 dot; // device x, y, radius, alpha
uniform vec2 view;
out vec2 q;
flat out vec4 d;
void main() {
  q = dot.xy + (corner * 2. - 1.) * (dot.z + 1.);
  gl_Position = vec4(q.x / view.x * 2. - 1., 1. - q.y / view.y * 2., 0., 1.);
  d = dot;
}`;
const DOT_FS = `#version 300 es
precision highp float;
in vec2 q;
flat in vec4 d;
out vec4 o;
void main() { float a = d.w * clamp(d.z + .5 - length(q - d.xy), 0., 1.); o = vec4(${C.ink.map((x) => (x / 255).toFixed(4))} , 1.) * a; }`;
const SEG_VS = `#version 300 es
layout(location = 0) in vec2 corner;
layout(location = 1) in vec4 ends; // device x, y of each end
layout(location = 2) in vec4 pen; // colour, width in device px
uniform vec2 view;
out vec2 q;
flat out vec4 e, c;
void main() {
  q = mix(min(ends.xy, ends.zw) - pen.w - 1., max(ends.xy, ends.zw) + pen.w + 1., corner);
  gl_Position = vec4(q.x / view.x * 2. - 1., 1. - q.y / view.y * 2., 0., 1.);
  e = ends; c = pen;
}`;
const SEG_FS = `#version 300 es
precision highp float;
in vec2 q;
flat in vec4 e, c;
out vec4 o;
void main() {
  vec2 ab = e.zw - e.xy, aq = q - e.xy;
  float a = clamp(c.w * .5 + .5 - length(aq - ab * clamp(dot(aq, ab) / max(dot(ab, ab), 1e-6), 0., 1.)), 0., 1.);
  o = vec4(c.rgb * a, a);
}`;
const MARK_VS = `#version 300 es
layout(location = 0) in vec2 corner;
layout(location = 1) in vec4 m0; // world x, y, radius, ring width
layout(location = 2) in vec4 m1; // fill
layout(location = 3) in vec4 m2; // ring
layout(location = 4) in vec4 m3; // dashes
uniform vec2 view;
uniform vec4 cam; // x, y, k, device px per css px
out vec2 q;
flat out vec4 c, f, r, d;
void main() {
  float s = cam.z * cam.w;
  c = vec4((cam.xy + m0.xy * cam.z) * cam.w, m0.z * s, max(m0.w * s, 1.));
  q = c.xy + (corner * 2. - 1.) * (c.z + c.w + 1.);
  gl_Position = vec4(q.x / view.x * 2. - 1., 1. - q.y / view.y * 2., 0., 1.);
  f = m1; r = m2; d = m3;
}`;
const MARK_FS = `#version 300 es
precision highp float;
in vec2 q;
flat in vec4 c, f, r, d;
out vec4 o;
void main() {
  vec2 v = q - c.xy;
  float l = length(v), fill = f.a * clamp(c.z + .5 - l, 0., 1.);
  float ring = r.a * clamp(c.w * .5 + .5 - abs(l - c.z), 0., 1.);
  if (d.x > 0. && fract(atan(v.y, v.x) / 6.2831853 * d.x) > .55) ring = 0.;
  o = vec4(f.rgb * fill, fill);
  o = vec4(r.rgb * ring, ring) + o * (1. - ring);
}`;

// ─── The compaction track ──────────────────────────────────────────────────
// Marching squares over a grid of the field at one level, keeping only its
// longest loop. The grid covers the balls wherever they reach, as the quad
// they are drawn on does, so the loop is the whole outline drawn: on the
// lattice of a TN-cell grid across the box, coarser only where the balls
// reach so far past the box that it would take more than TN cells a side.
// Scratch sized for that, reused by every layer.
const TN = 64, TM = TN + 1, TE = 2 * TM * TM;
const tVal = new Float32Array(TM * TM), tNb = new Int32Array(2 * TE), tPx = new Float32Array(TE), tPy = new Float32Array(TE), tSeen = new Uint8Array(TE);
let loopA = new Float32Array(2 * TE), loopB = new Float32Array(2 * TE);
const ball = new Float32Array(3 * (1 + NS)); // x, y, r of the traced blob's balls
function fieldAt(x, y) {
  let f = 1e9;
  for (let b = 0; b < ball.length; b += 3) {
    const r = ball[b + 2];
    if (r < .005) continue;
    const dx = x - ball[b], dy = y - ball[b + 1], d = Math.sqrt(dx * dx + dy * dy) - r;
    const h = Math.max(K - Math.abs(f - d), 0) / K;
    f = Math.min(f, d) - h * h * K * .25;
  }
  return f;
}
let tstep = 0, tx = 0, ty = 0; // the grid's cell, and its first point
// Edge ids: 2 * vertex + 0 for the edge going right, + 1 for the edge going down.
function cross(e, i, j, a, b, di, dj) {
  const k = a / (a - b);
  tPx[e] = tx + (i + di * k) * tstep; tPy[e] = ty + (j + dj * k) * tstep;
  return e;
}
function link(a, b) { tNb[2 * a + (tNb[2 * a] >= 0)] = b; tNb[2 * b + (tNb[2 * b] >= 0)] = a; }
function loopLength(L, n) {
  let s = 0;
  for (let k = 0; k < n; k++) { const l = (k + 1) % n; s += Math.hypot(L[2 * l] - L[2 * k], L[2 * l + 1] - L[2 * k + 1]); }
  return s;
}
// The longest loop's points into loopB; returns how many.
function longestLoop(lv) {
  // The balls' bounds, grown by the level and the smooth minimum's reach:
  // everywhere beyond is outside. The grid holds them and a cell more each
  // side, so its edge is outside too.
  let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity;
  for (let b = 0; b < ball.length; b += 3) {
    const r = ball[b + 2] + lv + K / 4;
    if (ball[b + 2] < .005) continue;
    x0 = Math.min(x0, ball[b] - r); x1 = Math.max(x1, ball[b] + r); y0 = Math.min(y0, ball[b + 1] - r); y1 = Math.max(y1, ball[b + 1] + r);
  }
  tstep = Math.max(2 * SPAN / TN, Math.max(x1 - x0, y1 - y0) / (TN - 3));
  const i0 = Math.floor(x0 / tstep) - 1, j0 = Math.floor(y0 / tstep) - 1;
  const nx = Math.ceil(x1 / tstep) + 1 - i0, ny = Math.ceil(y1 / tstep) + 1 - j0, m = nx + 1, E = 2 * m * (ny + 1);
  tx = i0 * tstep; ty = j0 * tstep;
  for (let j = 0; j <= ny; j++) for (let i = 0; i <= nx; i++) tVal[j * m + i] = fieldAt(tx + i * tstep, ty + j * tstep) - lv;
  tNb.fill(-1, 0, 2 * E); tSeen.fill(0, 0, E);
  for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) {
    const a0 = tVal[j * m + i], a1 = tVal[j * m + i + 1], a2 = tVal[(j + 1) * m + i + 1], a3 = tVal[(j + 1) * m + i];
    const v0 = a0 < 0, v1 = a1 < 0, v2 = a2 < 0, v3 = a3 < 0;
    if (v0 === v1 && v1 === v2 && v2 === v3) continue;
    const e0 = v0 !== v1 ? cross(2 * (j * m + i), i, j, a0, a1, 1, 0) : -1;
    const e1 = v1 !== v2 ? cross(2 * (j * m + i + 1) + 1, i + 1, j, a1, a2, 0, 1) : -1;
    const e2 = v3 !== v2 ? cross(2 * ((j + 1) * m + i), i, j + 1, a3, a2, 1, 0) : -1;
    const e3 = v0 !== v3 ? cross(2 * (j * m + i) + 1, i, j, a0, a3, 0, 1) : -1;
    if (e0 >= 0 && e1 >= 0 && e2 >= 0 && e3 >= 0) {
      // A saddle: the cell's centre decides which corners join.
      if ((a0 + a1 + a2 + a3) / 4 < 0 === v0) { link(e0, e1); link(e2, e3); } else { link(e3, e0); link(e1, e2); }
    } else link(e0 >= 0 ? e0 : e1 >= 0 ? e1 : e2, e3 >= 0 ? e3 : e2 >= 0 ? e2 : e1);
  }
  let best = -1, bestN = 0;
  for (let s = 0; s < E; s++) {
    if (tNb[2 * s] < 0 || tSeen[s]) continue;
    let n2 = 0, prev = -1, cur = s;
    while (!tSeen[cur]) {
      tSeen[cur] = 1;
      loopA[n2++] = tPx[cur]; loopA[n2++] = tPy[cur];
      const next = tNb[2 * cur] !== prev ? tNb[2 * cur] : tNb[2 * cur + 1];
      prev = cur; cur = next;
      if (cur < 0) break;
    }
    if (n2 < 6) continue;
    const len = loopLength(loopA, n2 / 2);
    if (len > best) { best = len; bestN = n2 / 2; const t = loopA; loopA = loopB; loopB = t; }
  }
  return bestN;
}

// The compaction dots on the track (the outline offset outward), at most
// MAXDOTS of them: the first at ten o'clock, halfway between the model's
// ball and Max's, then anticlockwise, each the pitch further along the
// track and at least the pitch away, in a straight line, from every dot
// before it, so a neck in the blob doesn't bunch them. When they don't all
// fit so, they share the whole track evenly instead. Into dotX, dotY;
// returns how many.
const MAXDOTS = 64, dotX = new Float32Array(MAXDOTS), dotY = new Float32Array(MAXDOTS);
const wX = new Float32Array(TE + 1), wY = new Float32Array(TE + 1), wS = new Float32Array(TE + 1);
let pn = 0, flip = false, seg = 0, qx = 0, qy = 0;
const at = (k) => (flip ? pn - 1 - (k % pn) : k % pn); // anticlockwise on screen, y down
const START = -5 * Math.PI / 6; // ten o'clock
function along(n, v) {
  while (seg < n - 2 && wS[seg + 1] < v) seg++; // n points walked
  const f = (v - wS[seg]) / (wS[seg + 1] - wS[seg] || 1);
  qx = wX[seg] + (wX[seg + 1] - wX[seg]) * f; qy = wY[seg] + (wY[seg + 1] - wY[seg]) * f;
}
function near(out, p) {
  for (let d = 0; d < out; d++) if (Math.hypot(qx - dotX[d], qy - dotY[d]) < p * .98) return true;
  return false;
}
// Walk loopB's n points, anticlockwise on screen or not, from where it
// crosses the ray from the centre at angle `ang`, furthest out: wX, wY are
// its points and wS the length walked to each. Returns its whole length.
function walk(n, ang, ccw) {
  const L = loopB, SX = Math.cos(ang), SY = Math.sin(ang);
  let a = 0;
  for (let k = 0; k < n; k++) { const l = (k + 1) % n; a += L[2 * k] * L[2 * l + 1] - L[2 * l] * L[2 * k + 1]; }
  pn = n; flip = a > 0 === ccw;
  // `v` is a point's side of the ray's line.
  let start = 0, sf = 0, far = -Infinity;
  for (let k = 0; k < n; k++) {
    const ax = L[2 * at(k)], ay = L[2 * at(k) + 1], bx = L[2 * at(k + 1)], by = L[2 * at(k + 1) + 1];
    const av = ay * SX - ax * SY, bv = by * SX - bx * SY;
    if ((av < 0) !== (bv < 0)) {
      const f = av / (av - bv), u = (ax + (bx - ax) * f) * SX + (ay + (by - ay) * f) * SY;
      if (u > far) { far = u; start = k; sf = f; }
    }
  }
  // Arc length from the start, walking the polyline.
  const x0 = L[2 * at(start)], y0 = L[2 * at(start) + 1];
  let px = x0 + (L[2 * at(start + 1)] - x0) * sf, py = y0 + (L[2 * at(start + 1) + 1] - y0) * sf, s = 0;
  wX[0] = px; wY[0] = py; wS[0] = 0;
  for (let k = 1; k <= n; k++) {
    const x = L[2 * at(start + k)], y = L[2 * at(start + k) + 1];
    s += Math.hypot(x - px, y - py);
    wX[k] = x; wY[k] = y; wS[k] = s;
    px = x; py = y;
  }
  seg = 0;
  return s;
}
function placeDots(n, count, pitch) {
  const s = walk(n, START, true);
  const drawn = Math.min(count, MAXDOTS);
  let u = 0, out = 0;
  along(n + 1, 0); dotX[out] = qx; dotY[out++] = qy;
  while (out < drawn) {
    u += pitch; along(n + 1, u);
    while (u < s && near(out, pitch)) { u += pitch * .05; along(n + 1, u); }
    if (u >= s) break;
    dotX[out] = qx; dotY[out++] = qy;
  }
  if (out === drawn) return out;
  seg = 0;
  for (let d = 0; d < drawn; d++) { along(n + 1, d * s / drawn); dotX[d] = qx; dotY[d] = qy; }
  return drawn;
}
// A hollow blob's outline, loopB's n points, walked clockwise from twelve
// o'clock into `line`: x, y and the length walked to each. Returns how many
// points (n + 1: the last is the first again).
const line = new Float32Array(3 * (TE + 1));
function outline(n) {
  walk(n, -Math.PI / 2, false);
  for (let k = 0; k <= n; k++) { line[3 * k] = wX[k]; line[3 * k + 1] = wY[k]; line[3 * k + 2] = wS[k]; }
  return n + 1;
}
// The dashes on outline L of np points, each pulled in at both ends by r
// along the outline (the round caps the pen draws past them), as segments
// into dashAt, x0, y0, x1, y1 each; returns how many. A dash too short for
// its caps is a dot at its middle.
const dashAt = new Float32Array(4 * (TE + 2 * DASHES));
function layDashes(L, np, r) {
  const s = L[3 * np - 1];
  let m = 0, j = 1;
  for (let d = 0; d < DASHES; d++) {
    let v0 = d * s / DASHES + r, v1 = (d + DUTY) * s / DASHES - r;
    if (v1 < v0) v0 = v1 = (v0 + v1) / 2;
    j = pointAt(L, np, j, v0); dashAt[m] = qx; dashAt[m + 1] = qy;
    // Each point inside the dash ends one segment and starts the next.
    for (; j < np - 1 && L[3 * j + 2] < v1; j++, m += 4) { dashAt[m + 2] = dashAt[m + 4] = L[3 * j]; dashAt[m + 3] = dashAt[m + 5] = L[3 * j + 1]; }
    j = pointAt(L, np, j, v1); dashAt[m + 2] = qx; dashAt[m + 3] = qy; m += 4;
  }
  return m / 4;
}
// The point at length v along outline L of np points, into qx, qy, looking
// from point j on; returns the point its stretch ends at.
function pointAt(L, np, j, v) {
  while (j < np - 1 && L[3 * j + 2] < v) j++;
  const a = 3 * (j - 1), f = (v - L[a + 2]) / (L[a + 5] - L[a + 2] || 1);
  qx = L[a] + (L[a + 3] - L[a]) * f; qy = L[a + 1] + (L[a + 4] - L[a + 1]) * f;
  return j;
}

// The track and the dots' pitch, in blob units, laid out as on a 260 px blob
// whatever the size: a small blob's dots are a scaled copy of a big one's,
// and on a 64 px one they clear the outline by about a pixel.
const TRACK_PX = 260, TRACK_LEVEL = .05 + 8 * 2 * SPAN / TRACK_PX, TRACK_PITCH = Math.max(.2, 9 * 2 * SPAN / TRACK_PX);

// A spring with a little give, so balls overshoot and settle like liquid;
// critically damped (26), it settles without overshooting. Returns how fast
// it moves, or soon will, in units a second: 0 once it is at rest. A long
// `dt` is taken in steps it stays stable in.
function pull(v, vel, i, goal, dt, damp, stiff = 170) {
  for (let n = Math.ceil(dt * 30), h = dt / n; n > 0; n--) {
    vel[i] += ((goal - v[i]) * stiff - vel[i] * damp) * h;
    v[i] += vel[i] * h;
  }
  const off = Math.abs(goal - v[i]), speed = Math.abs(vel[i]);
  return off > 1e-3 || speed > 1e-2 ? Math.max(speed, off * Math.sqrt(stiff)) : 0;
}

// A program, compiled while the page goes on: asking anything of one that is
// still compiling holds the page's thread until it is done (a blob's takes
// a good part of a frame or many, by the machine), so ask `ready` first,
// which finds its `uniforms`, by name, once it is.
function program(gl, vs, fs, uniforms) {
  const p = gl.createProgram(), shaders = [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]].map(([type, src]) => {
    const s = gl.createShader(type);
    gl.shaderSource(s, src); gl.compileShader(s);
    gl.attachShader(p, s);
    return s;
  });
  gl.linkProgram(p);
  return { p, shaders, uniforms, at: null };
}
function ready(gl, q) {
  if (q.at) return true;
  const parallel = gl.getExtension("KHR_parallel_shader_compile");
  if (parallel && !gl.getProgramParameter(q.p, parallel.COMPLETION_STATUS_KHR)) return false;
  if (!gl.getProgramParameter(q.p, gl.LINK_STATUS)) throw new Error([gl.getProgramInfoLog(q.p), ...q.shaders.map((s) => gl.getShaderInfoLog(s))].filter(Boolean).join("\n"));
  q.at = Object.fromEntries(q.uniforms.map((u) => [u, gl.getUniformLocation(q.p, u)]));
  return true;
}

// ─── The frame loop, shared by every layer ─────────────────────────────────
// It runs every frame while a step runs; else it sleeps between frames as
// long as the fastest motion in view takes to show: PACE_PX for liveness (a
// spin, a wobble, a disk), SPRING_PX for a spring; and it stops when
// nothing in view moves. A session that changes wakes it at once, but
// only where one of its blobs is in view: a blob off its canvas is drawn
// afresh as it comes into view, which moving the camera or the box wakes
// the loop for. A hidden page runs no frames, so the loop waits there.
const layers = [], steps = new Set();
let running = false, last = 0, nap = null; // nap: the timer to the next frame
function wake(s) {
  if ((running && !nap) || (s !== undefined && !layers.some((l) => l.shows(s)))) return;
  // What woke it starts now, so no more of the sleep than a frame counts.
  if (nap) { clearTimeout(nap); nap = null; last = Math.max(last, performance.now() - 1000 / 30); } else { running = true; last = performance.now(); }
  requestAnimationFrame(frame);
}
function frame(now) {
  // A frame's time can come before the wake that asked for it, by as long as
  // the task that woke the loop ran: never a step back, which flings the springs.
  const dt = clamp((now - last) / 1000, 0, 1);
  last = now;
  let next = Infinity; // ms until a frame is needed
  try {
    for (const s of steps) if (!s(now)) steps.delete(s);
    if (steps.size > 0) next = 0;
    for (const l of layers) next = Math.min(next, l.draw(now, dt));
  } finally {
    // A step or layer that throws stops the loop, rather than leaving it
    // running with no frame asked for, which no wake would start again.
    if (next < VOICE_MS) requestAnimationFrame(frame);
    else if (next < Infinity) nap = setTimeout(() => { nap = null; requestAnimationFrame(frame); }, next - 500 / 60); // half a frame early, for the frame nearest
    else running = false;
  }
}
export function onFrame(step) { steps.add(step); wake(); }

// ─── A layer: one canvas, and every blob in it ─────────────────────────────
// Null without WebGL2: the page then shows no blobs. A lost context draws
// nothing until the browser restores it, and then everything is rebuilt.
// `px` is how big a host not shown yet will be, square, in css px: its
// drawing buffer is that size from the start (see `draw`).
export function layer(host, px = 1) {
  const clip = document.createElement("div"), cv = document.createElement("canvas");
  cv.width = cv.height = Math.round(px * Math.min(3, devicePixelRatio || 1));
  // Blending alone orders what is drawn: no depth buffer, which would be as
  // big as the drawing buffer itself.
  const gl = cv.getContext("webgl2", { antialias: false, depth: false });
  if (!gl) return null;
  clip.style.cssText = "position: absolute; inset: 0; overflow: clip; pointer-events: none; z-index: 1";
  cv.style.cssText = "position: absolute; left: 0; top: 0; width: 100%; height: 100%";
  clip.append(cv);
  host.append(clip);

  let blobProg, wallsProg, dotProg, segProg, markProg, instBuf, dotBuf, segBuf, markBuf, blobVao, dotVao, segVao, markVao, atlasTex, uploaded, markSent;
  // The blob's program, with or without the walls (made once a blob offers
  // controls, for the first hover).
  const blobProgram = (walls) => program(gl, BLOB_VS, blobFs(walls), ["view", "atlasSize"]);
  const build = () => {
    blobProg = blobProgram(false); wallsProg = null; dotProg = program(gl, DOT_VS, DOT_FS, ["view"]); segProg = program(gl, SEG_VS, SEG_FS, ["view"]); markProg = program(gl, MARK_VS, MARK_FS, ["view", "cam"]);
    const quad = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, quad);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), gl.STATIC_DRAW);
    // A vertex array per program: the quad's corners, then per-instance vec4s.
    const vao = (buf, vec4s) => {
      const v = gl.createVertexArray();
      gl.bindVertexArray(v);
      gl.bindBuffer(gl.ARRAY_BUFFER, quad);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
      gl.bindBuffer(gl.ARRAY_BUFFER, buf);
      for (let k = 0; k < vec4s; k++) {
        gl.enableVertexAttribArray(k + 1);
        gl.vertexAttribPointer(k + 1, 4, gl.FLOAT, false, vec4s * 16, k * 16);
        gl.vertexAttribDivisor(k + 1, 1);
      }
      return v;
    };
    instBuf = gl.createBuffer(); dotBuf = gl.createBuffer(); segBuf = gl.createBuffer(); markBuf = gl.createBuffer();
    blobVao = vao(instBuf, INST / 4); dotVao = vao(dotBuf, 1); segVao = vao(segBuf, 2); markVao = vao(markBuf, MARK / 4);
    markSent = -1;
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    atlasTex = gl.createTexture();
    uploaded = -1;
  };
  build();
  cv.addEventListener("webglcontextlost", (e) => e.preventDefault());
  cv.addEventListener("webglcontextrestored", () => { build(); shown = null; wake(); });

  // The blobs, struct-of-arrays: per blob, its box, the session it shows,
  // its box's size and place in `host`, a hollow one's outline as last traced
  // (the balls it was traced from, and how many points), its balls'
  // radii and gaps and their velocities, its colours, turns and disks, its
  // track's dots as last traced, its instance as last drawn, and the ball
  // a mouse is on (0 none, 1 the centre, 2 + k ball k).
  let cap = 0, count = 0;
  const boxes = [], sessions = [], outlines = [], dotsOf = [];
  const a = {};
  const FIELDS = [["SIZE", Float32Array, 1], ["DOCX", Float32Array, 1], ["DOCY", Float32Array, 1],
    ["R", Float32Array, 1 + NS], ["RV", Float32Array, 1 + NS], ["G", Float32Array, NS], ["GV", Float32Array, NS],
    ["X", Float32Array, NS], ["Y", Float32Array, NS], ["COL", Float32Array, 9], ["SPIN", Float32Array, 1], ["TICK", Float64Array, 1], ["PULSE", Float32Array, 1], ["PULSEV", Float32Array, 1], ["PULSED", Float32Array, 1], ["GEAR", Float32Array, 1],
    ["DISK", Float64Array, DISKS], ["DISKAT", Uint8Array, 1], ["LASTDISK", Float64Array, 1], ["SEEN", Float64Array, 1],
    ["BASE", Float32Array, 1], ["WX", Float32Array, 1], ["WY", Float32Array, 1], ["WORLD", Uint8Array, 1],
    ["MID", Float32Array, 2], ["MIDV", Float32Array, 2], ["TRACED", Float32Array, 3 * (1 + NS)], ["NPTS", Uint16Array, 1],
    ["PIPS", Float32Array, 1], ["HOLLOW", Uint8Array, 1], ["NDOTS", Uint16Array, 1], ["SHOWN", Float32Array, INST], ["HOVER", Uint8Array, 1]];
  // The world's camera, and its marks.
  let cam = { x: 0, y: 0, k: 1 }, marks = new Float32Array(0), nmarks = 0, marksVersion = 0;
  let inst = new Float32Array(0), dots = new Float32Array(4 * 64), segs = new Float32Array(8 * 64);
  const grow = () => {
    const n = Math.max(8, cap * 2);
    for (const [name, A, per] of FIELDS) { const g = new A(n * per); if (a[name]) g.set(a[name]); a[name] = g; }
    inst = new Float32Array(n * INST);
    cap = n;
  };

  // Where each box is in `host`, and its size, read as the browser says the
  // host's or a box's size changed, once it has laid the page out: read in a
  // frame, they would have it lay the page out there. A box not in the page
  // is put far off.
  let hostW = 0, hostH = 0;
  const resized = new ResizeObserver(() => { hostW = host.clientWidth; hostH = host.clientHeight; measure(); wake(); });
  resized.observe(host);
  let cover = null, shown = null; // the cover, and the scene last drawn
  // The canvas's size in device px, from the host's as last observed.
  const canvas = () => { const dpr = Math.min(3, devicePixelRatio || 1); return { W: Math.round(hostW * dpr), H: Math.round(hostH * dpr), dpr }; };
  // Where blob i's box is on the canvas, in device px, into `xy`, its size
  // set for the camera; false while it is hidden or out of the page.
  const xy = new Float64Array(2);
  const placed = (i, dpr) => {
    if (a.WORLD[i]) {
      if (a.WORLD[i] === 2) return false;
      a.SIZE[i] = a.BASE[i] * cam.k;
      xy[0] = (cam.x + a.WX[i] * cam.k - a.SIZE[i] / 2) * dpr; xy[1] = (cam.y + a.WY[i] * cam.k - a.SIZE[i] / 2) * dpr;
    } else {
      if (a.DOCX[i] < -1e8) return false;
      xy[0] = a.DOCX[i] * dpr; xy[1] = a.DOCY[i] * dpr;
    }
    return true;
  };
  // Whether a box at x, y of `size` device px shows: on the canvas, and not
  // wholly under the cover.
  const inView = (x, y, size, W, H, dpr) => !(x + size < 0 || y + size < 0 || x > W || y > H)
    && !(cover && x >= cover.l * dpr && y >= cover.t * dpr && x + size <= cover.r * dpr && y + size <= cover.b * dpr);
  // Whether any mark is in view now.
  const marksShown = () => {
    const { W, H, dpr } = canvas();
    for (let j = 0; j < nmarks; j++) {
      const r = (marks[MARK * j + 2] * cam.k + 2) * dpr, x = (cam.x + marks[MARK * j] * cam.k) * dpr - r, y = (cam.y + marks[MARK * j + 1] * cam.k) * dpr - r;
      if (inView(x, y, 2 * r, W, H, dpr)) return true;
    }
    return false;
  };
  // Whether blob i is in view now.
  const visible = (i) => { const { W, H, dpr } = canvas(); return W > 0 && H > 0 && placed(i, dpr) && inView(xy[0], xy[1], a.SIZE[i] * dpr, W, H, dpr); };
  const order = []; // the blobs last drawn, by instance
  let atBox = null; // the box `at` measured this frame, and its rect
  const measure = () => {
    const h = host.getBoundingClientRect(), k = host.offsetWidth ? h.width / host.offsetWidth : 1;
    for (let i = 0; i < count; i++) {
      if (a.WORLD[i]) continue;
      const r = boxes[i].getBoundingClientRect();
      a.DOCX[i] = r.width ? (r.left - h.left) / k : -1e9; a.DOCY[i] = (r.top - h.top) / k;
      if (r.width) a.SIZE[i] = r.width / k;
    }
  };

  // A new blob: its balls idle, in its state's colours and place.
  const start = (i, s) => {
    const st = STATES[s.state];
    a.LASTDISK[i] = -1e9; a.SEEN[i] = s.lastPacket; a.TICK[i] = performance.now(); a.PULSE[i] = a.PULSEV[i] = a.PULSED[i] = 0; a.R[(1 + NS) * i] = .4;
    for (let k = 0; k < NS; k++) { a.R[(1 + NS) * i + 1 + k] = k < SAT_KEYS.length ? IDLE.r : 0; a.G[NS * i + k] = k < SAT_KEYS.length ? IDLE.g : CONTROL.g; }
    a.COL.set((s.hollow ? st.hollowCol : st.col).flat(), 9 * i);
    a.MID.set(st.mid, 2 * i);
    a.TRACED[3 * (1 + NS) * i] = NaN; outlines[i] = new Float32Array(0); dotsOf[i] = new Float32Array(0);
    a.HOVER[i] = 0;
  };
  // How many compaction dots blob i shows: none below DETAIL.
  const pipsOf = (i) => sessions[i].pips > 0 && a.SIZE[i] >= DETAIL ? sessions[i].pips : 0;
  // Blob i's balls into `ball`, for tracing.
  const balls = (i) => {
    const { R, X, Y } = a;
    ball[0] = 0; ball[1] = 0; ball[2] = R[(1 + NS) * i];
    for (let k = 0; k < NS; k++) { ball[3 + 3 * k] = X[NS * i + k]; ball[4 + 3 * k] = Y[NS * i + k]; ball[5 + 3 * k] = R[(1 + NS) * i + 1 + k]; }
  };
  const kept = {
    // An empty box of css size px, for the canvas to draw `s`'s blob in.
    add(px, s) {
      const box = document.createElement("div");
      box.className = "blob";
      box.style.width = box.style.height = px + "px";
      if (count === cap) grow();
      const i = count++;
      boxes[i] = box; sessions[i] = s;
      a.SIZE[i] = px; a.WORLD[i] = 0; a.DOCX[i] = -1e9;
      start(i, s);
      resized.observe(box);
      return box;
    },
    // Forget a box: the last blob takes its place.
    remove(box) {
      const i = boxes.indexOf(box);
      if (i < 0) return;
      const j = --count;
      boxes[i] = boxes[j]; sessions[i] = sessions[j]; outlines[i] = outlines[j]; dotsOf[i] = dotsOf[j];
      boxes.length = sessions.length = outlines.length = dotsOf.length = count;
      for (const [name, , per] of FIELDS) a[name].copyWithin(i * per, j * per, (j + 1) * per);
      if (box instanceof Element) resized.unobserve(box);
      wake();
    },
    // Boxes moved without a size changing.
    moved() { measure(); wake(); },
    // A blob in the world, in a box of px at zoom 1, centred where `at` says.
    put(px, s) {
      const h = { at(x, y) {
          const i = boxes.indexOf(h);
          if (a.WX[i] === x && a.WY[i] === y) return;
          const was = visible(i);
          a.WX[i] = x; a.WY[i] = y;
          if (was || visible(i)) wake();
        },
        hide(on) { const i = boxes.indexOf(h), w = on ? 2 : 1; if (a.WORLD[i] !== w) { a.WORLD[i] = w; wake(); } },
        set(s2) { sessions[boxes.indexOf(h)] = s2; }, remove() { kept.remove(h); } };
      if (count === cap) grow();
      const i = count++;
      boxes[i] = h; sessions[i] = s;
      a.BASE[i] = px; a.SIZE[i] = px; a.WORLD[i] = 1;
      start(i, s);
      wake();
      return h;
    },
    camera(x, y, k) { cam = { x, y, k }; wake(); },
    // What a tap at the client point x, y on box's blob acts on (HIT): the
    // centre ("centre") or an offered control ("max", "stop",
    // "interrupt"), or null off the blob. The box is measured once a frame
    // at most, so a pointer's every move costs no layout.
    at(box, x, y) {
      const i = boxes.indexOf(box);
      if (i < 0) return null;
      if (atBox?.box !== box) { atBox = { box, rect: box.getBoundingClientRect() }; requestAnimationFrame(() => { atBox = null; }); }
      const b = atBox.rect, unit = b.width / (2 * SPAN), s = sessions[i];
      const u = (x - b.left - b.width / 2) / unit + a.MID[2 * i], v = (y - b.top - b.height / 2) / unit + a.MID[2 * i + 1];
      balls(i);
      let on = fieldAt(u, v) <= HIT.margin / unit, best = null, near = Infinity;
      for (let k = 0; k <= NS; k++) {
        const r = ball[3 * k + 2];
        if (r < .005) continue;
        const name = k && s.offers.has(BALLS[k - 1]) ? BALLS[k - 1] : "centre", d = Math.hypot(u - ball[3 * k], v - ball[3 * k + 1]);
        if ((!k || name !== "centre") && d <= HIT.min / 2 / unit) on = true;
        if (d * d - r * r < near) { near = d * d - r * r; best = name; }
      }
      return on ? best : null;
    },
    // The ball of box's blob a mouse is on, as `at` names it, or null.
    hover(box, name) {
      const i = boxes.indexOf(box), h = name === null ? 0 : name === "centre" ? 1 : BALLS.indexOf(name) + 2;
      if (h === 1 && name !== "centre") throw new Error(`hover: no ball is named ${name}`);
      if (i < 0 || a.HOVER[i] === h) return;
      a.HOVER[i] = h; wake();
    },
    // The marks, MARK floats each, as they are now.
    // A frame only where marks in view change: some were or now are.
    marks(m, n) {
      const were = marksShown();
      marks = m; nmarks = n; marksVersion++;
      if (were || marksShown()) wake();
    },
    // Whether a blob of session s is in view, so a change to it is seen.
    shows(s) {
      for (let i = 0; i < count; i++) if (sessions[i] === s && visible(i)) return true;
      return false;
    },
    cover(rect) { cover = rect; wake(); },
    draw(now, dt) {
      if (gl.isContextLost()) return Infinity;
      // Nothing is drawn until the programs are compiled: a frame or a few.
      if (![blobProg, dotProg, segProg, markProg].every((q) => ready(gl, q))) return 0;
      const { W, H, dpr } = canvas();
      // A host with no size, a closed card's dock, shows nothing: the canvas
      // keeps its buffer, cleared, for when it is shown again. Sizing it to
      // nothing and back takes the buffer down and up, and with it the GPU's
      // queue (seconds on SwiftShader).
      if (W === 0 || H === 0) {
        if (shown !== null) { gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT); shown = null; }
        return Infinity;
      }
      // ms until this layer next needs a frame.
      let drawn = 0, next = Infinity, changed = false;
      const kc = 1 - Math.exp(-dt / FADE_S);
      for (let i = 0; i < count; i++) {
        if (!placed(i, dpr)) continue;
        const x = xy[0], y = xy[1], size = a.SIZE[i] * dpr;
        if (!inView(x, y, size, W, H, dpr)) continue;
        const pace = sessions[i].pace(now) * a.SIZE[i] / (2 * SPAN);
        if (pace > 0) next = Math.min(next, Math.max(PACE_MS, 1000 * PACE_PX / pace));
        const o = drawn++;
        next = Math.min(next, Math.max(sessions[i].voice === null ? 0 : VOICE_MS, this.blob(i, o, now, dt, kc, x, y, size)));
        if (order[o] !== i) { order[o] = i; changed = true; }
        if (!changed && this.changed(i, o)) changed = true;
      }
      const scene = `${W} ${H} ${cam.x} ${cam.y} ${cam.k} ${marksVersion} ${atlasVersion} ${drawn}`;
      if (!changed && shown === scene) return next;
      shown = scene;
      // The drawing buffer is sized when there is something to draw, and
      // kept, cleared, while nothing is in view: a new size holds the page's
      // thread until the GPU has done all it was asked before, which as a
      // card opens over the map, or closes, is a lot.
      const empty = drawn === 0 && !marksShown();
      if (!empty && (cv.width !== W || cv.height !== H)) { cv.width = W; cv.height = H; }
      if (empty) { gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT); return next; }
      let ndots = 0, nsegs = 0, walled = false;
      for (let o = 0; o < drawn; o++) {
        const i = order[o], b = INST * o;
        if (inst[b + 46] > .5) wallsProg ??= blobProgram(true);
        if (inst[b + 46] > 1.5) walled = true;
        a.SHOWN.set(inst.subarray(b, b + INST), INST * i);
        this.trace(i, inst[b + 2]);
        ndots = this.dots(i, ndots, inst[b], inst[b + 1], inst[b + 2]);
        nsegs = this.dashes(i, nsegs, inst[b], inst[b + 1], inst[b + 2], inst[b + 3]);
      }
      gl.viewport(0, 0, W, H);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT);
      if (uploaded !== atlasVersion) {
        gl.bindTexture(gl.TEXTURE_2D, atlasTex);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.R16F, COLS * CELL, atlasRows * CELL, 0, gl.RED, gl.FLOAT, atlas);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
        uploaded = atlasVersion;
      }
      if (nmarks) {
        gl.useProgram(markProg.p);
        gl.uniform2f(markProg.at.view, W, H);
        gl.uniform4f(markProg.at.cam, cam.x, cam.y, cam.k, dpr);
        gl.bindBuffer(gl.ARRAY_BUFFER, markBuf);
        if (markSent !== marksVersion) { gl.bufferData(gl.ARRAY_BUFFER, marks.subarray(0, MARK * nmarks), gl.DYNAMIC_DRAW); markSent = marksVersion; }
        gl.bindVertexArray(markVao);
        gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, nmarks);
      }
      if (drawn) {
        // Drawn without the walls until their program is ready, then again.
        const bp = walled && ready(gl, wallsProg) ? wallsProg : blobProg;
        if (walled && bp !== wallsProg) { shown = null; next = 0; }
        gl.useProgram(bp.p);
        gl.uniform2f(bp.at.view, W, H);
        gl.uniform2f(bp.at.atlasSize, COLS * CELL, atlasRows * CELL);
        gl.bindBuffer(gl.ARRAY_BUFFER, instBuf);
        gl.bufferData(gl.ARRAY_BUFFER, inst.subarray(0, INST * drawn), gl.STREAM_DRAW);
        gl.bindVertexArray(blobVao);
        gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, drawn);
      }
      if (ndots) {
        gl.useProgram(dotProg.p);
        gl.uniform2f(dotProg.at.view, W, H);
        gl.bindBuffer(gl.ARRAY_BUFFER, dotBuf);
        gl.bufferData(gl.ARRAY_BUFFER, dots.subarray(0, 4 * ndots), gl.STREAM_DRAW);
        gl.bindVertexArray(dotVao);
        gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, ndots);
      }
      if (nsegs) {
        gl.useProgram(segProg.p);
        gl.uniform2f(segProg.at.view, W, H);
        gl.bindBuffer(gl.ARRAY_BUFFER, segBuf);
        gl.bufferData(gl.ARRAY_BUFFER, segs.subarray(0, 8 * nsegs), gl.STREAM_DRAW);
        gl.bindVertexArray(segVao);
        gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, nsegs);
      }
      return next;
    },
    // Blob i, animated to `now` and written as instance `o`, its box at x, y:
    // centred in it, unless it is in the world; returns the ms until its
    // springs or colours have moved enough to draw: Infinity at rest.
    blob(i, o, now, dt, kc, x, y, size) {
      const { R, RV, G, GV, X, Y, COL, SPIN, GEAR, DISK, DISKAT, LASTDISK, SEEN, MID, MIDV } = a;
      const s = sessions[i], name = s.shown(now), st = STATES[name], t = (now - s.since) / 1000, px = a.SIZE[i];
      const col = s.hollow ? st.hollowCol : st.col;

      // The balls: each radius and gap springs towards the state's; Max's
      // voice swells the microphone, on a stiffer spring that keeps up with it.
      const units = 2 * SPAN / (px * s.scale), least = CONTROL.px * units, swell = SWELL * units, on = a.HOVER[i] - 2; // on: the hovered ball k, -1 the centre
      let speed = pull(R, RV, (1 + NS) * i, st.centre + (on === -1 ? swell : 0), dt, 17), fading = 0;
      const spring = (...p) => { speed = Math.max(speed, pull(...p)); };
      const c0 = R[(1 + NS) * i];
      for (let k = 0; k < 2; k++) spring(MID, MIDV, 2 * i + k, st.mid[k], dt, 26);
      for (let k = 0; k < 3; k++) {
        let gr = satR(st, k), gg = satG(st, k);
        if (name === "first" && k === 0) gr = .36; // and swelling, in time (below)
        if (name === "starting") { // budding out of the centre in turn, and off it
          const ph = (t * .9 - k / 3) % 1;
          gr = .2 * Math.sin(Math.PI * ph); gg = .25 + .5 * ph - st.centre - gr;
        }
        if (name === "loading") gr = IDLE.r + .07 * Math.sin(t * 5 - k * 2 * Math.PI / 3); // circling the centre, swelling in turn
        const r = (1 + NS) * i + 1 + k, g = NS * i + k, an = SAT_ANG[k] + (name === "loading" ? t * 2.2 : 0), heard = SAT_KEYS[k] === "max" && s.voice !== null;
        if (k === MIC && s.offers.has("max")) gr = Math.max(gr, CONTROL.mic, least);
        if (heard) gr += VOICE * s.voice;
        if (on === k) gr += swell;
        // The first token's swell rides on the model's spring, not in it, on
        // an amplitude that springs in and out with the state: a goal that
        // moved every frame would keep the spring, and the loop, at work.
        // It keeps the clock's phase, so it doesn't jump as the state goes.
        if (k === 0) R[r] -= a.PULSED[i];
        if (heard) spring(R, RV, r, gr, dt, 28, 400); else spring(R, RV, r, gr, dt, 17);
        if (k === 0) {
          spring(a.PULSE, a.PULSEV, i, name === "first" ? .06 : 0, dt, 17);
          a.PULSED[i] = a.PULSE[i] * Math.sin(now / 200); R[r] += a.PULSED[i];
        }
        spring(G, GV, g, gg, dt, 26);
        if (R[r] < 0) R[r] = 0;
        const d = c0 + R[r] + G[g] + (st.still ? 0 : WOB * Math.sin(now / 700 + an * 3));
        X[g] = Math.cos(an) * d; Y[g] = Math.sin(an) * d;
      }
      // The controls, out of the microphone's ball.
      for (let k = SAT_KEYS.length; k < NS; k++) {
        const r = (1 + NS) * i + 1 + k, g = NS * i + k, mic = NS * i + MIC, an = CONTROLS[BALLS[k]];
        spring(R, RV, r, s.offers.has(BALLS[k]) ? Math.max(CONTROL.r, least) + (on === k ? swell : 0) : 0, dt, 17);
        if (R[r] < 0) R[r] = 0;
        const d = R[(1 + NS) * i + 1 + MIC] + R[r] + CONTROL.g;
        X[g] = X[mic] + Math.cos(an) * d; Y[g] = Y[mic] + Math.sin(an) * d;
      }
      for (let k = 0; k < 9; k++) {
        const off = col[k / 3 | 0][k % 3] - COL[9 * i + k];
        COL[9 * i + k] += off * kc;
        if (Math.abs(off) > .5) fading = Math.max(fading, Math.abs(off));
      }
      // The spin follows the clock, not the frames, which come further apart
      // while nothing else moves.
      if (name === "streaming") SPIN[i] = (SPIN[i] + Math.min(now - a.TICK[i], 1000) / 1000 * 1.4) % (2 * Math.PI);
      a.TICK[i] = now;
      if (name === "tools" || name === "listening" || name === "children") {
        const period = name === "tools" ? .6 : 2, n = Math.floor(t / period), f = Math.min(1, (t / period - n) * 3);
        GEAR[i] = (n + 1 - Math.pow(1 - f, 3)) * Math.PI / 3; // a tooth a step: the gear has six
      }

      // Liveness: a packet since the last disk starts one, at most every 0.2 s.
      if (s.lastPacket > SEEN[i] && now - LASTDISK[i] >= DISK_GAP) {
        SEEN[i] = s.lastPacket; LASTDISK[i] = now;
        DISK[DISKS * i + DISKAT[i]] = now; DISKAT[i] = (DISKAT[i] + 1) % DISKS;
      }

      const b0 = INST * o, active = SAT_KEYS.indexOf(st.active) + 1, show = +(px >= DETAIL);
      const unit = a.WORLD[i] ? 0 : size / (2 * SPAN);
      inst[b0] = x - MID[2 * i] * unit; inst[b0 + 1] = y - MID[2 * i + 1] * unit; inst[b0 + 2] = size; inst[b0 + 3] = size / px;
      const mark = a.HOVER[i] === 1 ? BOTTOM : s.mark;
      inst[b0 + 4] = c0; inst[b0 + 5] = active; inst[b0 + 6] = glyph(mark); inst[b0 + 7] = c0 * (typeof mark === "string" && !isRole(mark) ? TEXT_R : ROLE_R);
      for (let k = 0; k < NS; k++) {
        const r = R[(1 + NS) * i + 1 + k], b = b0 + (k < SAT_KEYS.length ? 8 + 4 * k : 48 + 4 * (k - SAT_KEYS.length));
        inst[b] = X[NS * i + k]; inst[b + 1] = Y[NS * i + k]; inst[b + 2] = r;
        inst[b + 3] = show * (k >= SAT_KEYS.length || active === k + 1 || s.offers.has(BALLS[k]) ? (name === "first" && k === 0 ? .55 : 1) : st.bare ? 0 : .45);
      }
      for (let k = 0; k < 9; k++) inst[b0 + 20 + 4 * (k / 3 | 0) + k % 3] = COL[9 * i + k] / 255;
      inst[b0 + 23] = SPIN[i]; inst[b0 + 27] = GEAR[i];
      inst[b0 + 31] = s.voice === null ? 0 : Math.max(1e-3, ((now - s.heard) / RING_MS) % 1);
      for (let k = 0; k < 3; k++) inst[b0 + 32 + k] = COL[9 * i + 6 + k] / 255; // the mark, in its icons' colour
      inst[b0 + 35] = show;
      for (let k = 0; k < DISKS; k++) {
        const t1 = DISK[DISKS * i + (DISKAT[i] + k) % DISKS], age = (now - t1) / DISK_MS; // oldest first
        inst[b0 + 36 + k] = t1 > 0 && age < 1 ? age : -1;
      }
      inst[b0 + 44] = inst[b0 + 45] = s.hollow ? 0 : 1; inst[b0 + 46] = +s.offers.has("max") + (a.HOVER[i] ? 2 : 0);
      let reach = c0;
      for (let k = 0; k < NS; k++) reach = Math.max(reach, Math.max(Math.abs(X[NS * i + k]), Math.abs(Y[NS * i + k])) + R[(1 + NS) * i + 1 + k]);
      inst[b0 + 47] = Math.max(1, (reach + K) / SPAN);
      return Math.min(1000 * SPRING_PX * 2 * SPAN / (px * speed), 1000 * FADE_S * FADE / fading);
    },
    // Whether blob i's instance `o` differs from what was last drawn of it
    // by more than the eye can see (KIND), or its dots, the one thing it
    // shows that its instance doesn't hold, have changed in number.
    changed(i, o) {
      if (pipsOf(i) !== a.PIPS[i]) return true;
      const b = INST * o, s = INST * i, S = a.SHOWN, unit = inst[b + 2] / (2 * SPAN);
      for (let k = 0; k < INST; k++) {
        const d = Math.abs(inst[b + k] - S[s + k]), kind = KIND[k];
        const tol = kind === PX ? STEP : kind === UNITS ? STEP / unit : kind === COLOUR ? .5 / 255
          : kind === TURN ? STEP / (unit * Math.max(inst[b + (k === 23 ? 10 : 14)], 1e-3)) : 0;
        if (!(d <= tol)) return true;
      }
      return false;
    },
    // Blob i's track's dots, if it has compactions and is big enough to
    // show them, and its outline, if it is hollow, in blob units, traced
    // again only once its balls have moved STEP device px, at `size`, or
    // what it needs has changed.
    trace(i, size) {
      const s = sessions[i], pips = pipsOf(i), T = a.TRACED, t0 = ball.length * i, tol = STEP * 2 * SPAN / size;
      balls(i);
      let moved = pips !== a.PIPS[i] || +s.hollow !== a.HOLLOW[i];
      for (let k = 0; k < ball.length && !moved; k++) if (!(Math.abs(ball[k] - T[t0 + k]) <= tol)) moved = true;
      if (!moved) return;
      T.set(ball, t0); a.PIPS[i] = pips; a.HOLLOW[i] = +s.hollow;
      if (pips > 0) {
        const m = longestLoop(TRACK_LEVEL), placed = m ? placeDots(m, pips, TRACK_PITCH) : 0;
        if (dotsOf[i].length < 2 * placed) dotsOf[i] = new Float32Array(2 * placed);
        for (let d = 0; d < placed; d++) { dotsOf[i][2 * d] = dotX[d]; dotsOf[i][2 * d + 1] = dotY[d]; }
        a.NDOTS[i] = placed;
      } else a.NDOTS[i] = 0;
      if (s.hollow) {
        const m = longestLoop(0), np = m ? outline(m) : 0;
        if (outlines[i].length < 3 * np) outlines[i] = new Float32Array(6 * np);
        outlines[i].set(line.subarray(0, 3 * np));
        a.NPTS[i] = np;
      }
    },
    // Blob i's compaction dots, as last traced, written from dot `n`, its
    // quad at x, y; returns the next.
    dots(i, n, x, y, size) {
      const placed = a.NDOTS[i], at = dotsOf[i], unit = size / (2 * SPAN);
      if (placed === 0) return n;
      if (4 * (n + placed) > dots.length) { const d = new Float32Array(dots.length * 2 + 4 * placed); d.set(dots); dots = d; }
      for (let d = 0; d < placed; d++) {
        const b = 4 * n++;
        dots[b] = x + size / 2 + at[2 * d] * unit; dots[b + 1] = y + size / 2 + at[2 * d + 1] * unit;
        dots[b + 2] = DOT * unit; dots[b + 3] = Math.max(.22, .7 - d * .07);
      }
      return n;
    },
    // Blob i's dashes, if it is hollow, written from segment `n` in its
    // edge's colour, its quad at x, y, `dpr` device px a css px; laid on
    // the outline as last traced each draw, its round ends inside its
    // length at any zoom, so a small blob's gaps stay open. Returns the next.
    dashes(i, n, x, y, size, dpr) {
      if (!sessions[i].hollow || a.NPTS[i] < 2) return n;
      const unit = size / (2 * SPAN), cx = x + size / 2, cy = y + size / 2, w = Math.max(EDGE * unit, dpr), col = a.COL;
      const placed = layDashes(outlines[i], a.NPTS[i], w / 2 / unit);
      if (8 * (n + placed) > segs.length) { const g = new Float32Array(segs.length * 2 + 8 * placed); g.set(segs); segs = g; }
      for (let d = 0; d < placed; d++) {
        const b = 8 * n++;
        for (let k = 0; k < 4; k++) segs[b + k] = (k & 1 ? cy : cx) + dashAt[4 * d + k] * unit;
        for (let k = 0; k < 3; k++) segs[b + 4 + k] = col[9 * i + 3 + k] / 255;
        segs[b + 7] = w;
      }
      return n;
    },
  };
  layers.push(kept);
  return { add: kept.add, remove: kept.remove, moved: kept.moved, put: kept.put, camera: kept.camera, marks: kept.marks, cover: kept.cover, at: kept.at, hover: kept.hover };
}
