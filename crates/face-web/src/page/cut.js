import { sameOn } from "./looking.js";

// ─── Whose words are whose, as Max moves between what he looks at ──────────
// He talks without a stop from one picture to the next (closeup.js), and a
// sentence stays with what was open as it began. So the words in the box are
// all on one thing, and once a sentence begins on another, what is before it
// is staged as said on the first, and the rest is on the other (`compose.js`).
// Dictated words show up a moment after he says them, some change after
// that, and a dropped connection can bring all of them anew: so a word
// counts for what was open LAG before it came, and a change to words already
// staged reaches them there (`revise`).
const LAG = 700;  // ms
// Dictated words after this long with none begin a sentence of their own.
const REST = 1500;  // ms

const ENDED = /[.?!…]["'”’)\]]*\s*$/;
const blank = (s) => !s.trim();
// What he looked at, the last from LAG ago on; what words that came at the
// end of the box came on, by where they begin, since those before may still
// be of the sentence under way; and when the last dictated ones came.
let views = [{ on: null, since: -Infinity }], marks = [], heard = -Infinity;

/** What fills his window from now, null with nothing open. */
export function lookAt(on) {
  const now = performance.now(), late = views.findLastIndex((v) => v.since <= now - LAG);
  views = [...views.slice(Math.max(0, late)), { on, since: now }];
}
/** What new words are on: those he `spoke`, or typed. */
export const onNow = (spoke) => (spoke && views.findLast((v) => v.since <= performance.now() - LAG) || views.at(-1)).on;
/** The box holds other words: none of these is still to be cut. */
export function uncut() { marks = []; }
// Whether words dictated now begin a sentence whatever they follow; asked
// once for each batch of them.
export function rested() {
  const was = heard;
  heard = performance.now();
  return heard - was > REST;
}

// The box read `text`, said on `on`, and now reads `put` for its `cut`
// letters at `at`, which he `spoke`, after a `rest`, or typed.
export function came(text, on, at, cut, put, { spoke = false, rest = false } = {}) {
  const grew = put.length - cut, words = [...put.matchAll(/\s*\S+/g)];
  const past = (n) => text.slice(at, n).split(/\s+/).filter(Boolean).length;
  // One within the change stays past as many words, never within one.
  for (const m of marks) if (m.at >= at + cut) m.at += grew; else if (m.at > at) m.at = at + (words[past(m.at)]?.index ?? put.length);
  if (blank(text)) { marks = []; return; }
  if (!blank(text.slice(at + cut))) return;
  // The last words changed are not new ones: what is new is past as many.
  const fresh = words[past(at + cut)];
  if (!fresh) return;
  const now = onNow(spoke);
  // He may type his next sentence with no space before it.
  const starts = rest || ENDED.test(text.slice(0, at) + put.slice(0, fresh.index));
  if (rest || !sameOn(now, marks.length ? marks.at(-1).on : on)) marks.push({ at: at + fresh.index, on: now, starts });
}
/** Where `text`, said on `on`, is next cut, and what the rest is on; or null. */
export function nextCut(text, on) {
  if (!marks.length) return null;
  const ends = [...text.matchAll(/(?:[.?!…]["'”’)\]]*\s|\n)\s*(?=\S)/g)].map((m) => m.index + m[0].length);
  const rests = marks.filter((m) => m.starts && !blank(text.slice(m.at))).map((m) => m.at + /^\s*/.exec(text.slice(m.at))[0].length);
  for (const at of [...ends, ...rests].sort((a, b) => a - b)) {
    const of = marks.findLast((m) => m.at <= at);
    if (at > 0 && of && !sameOn(of.on, on)) return { at, on: of.on };
  }
  return null;
}
/** The box now begins at `at`. */
export function cutAt(at) { marks = marks.filter((m) => m.at > at).map((m) => ({ ...m, at: m.at - at })); }

// ─── The dictated words, as the transcript changes ─────────────────────────
// The transcript `l.T` runs through the pieces cut from the box while it was
// dictated into, `{P, E, start, text, on}`, each holding its letters from P
// to E at `start` in its text, and then through the box, from `l.P` at
// `l.start`. Between two may be words he edited, which are his and no longer
// change.
/** The dictation `l`'s box cut at `at`, its text there `text`, said on `on`. */
export function cutDictated(l, text, at, on) {
  const said = text.slice(0, at).trimEnd(), to = (i) => Math.min(l.T.length, l.P + Math.max(0, i - l.start));
  l.pieces.push({ P: l.P, E: to(said.length), start: l.start, text: said, on });
  l.P = to(at);
  l.start = Math.max(0, l.start - at);
}
/**
 * The transcript's change `e` made in the pieces and, by `splice`, the box. The
 * new words go where the change begins; what it takes goes from each.
 * @param {(from: number, cut: number, put: string) => void} splice
 */
export function revise(l, e, splice) {
  const a = e.at, b = a + e.cut, n = e.put.length, grew = n - e.cut, T = l.T.slice(0, a) + e.put + l.T.slice(b);
  const box = { P: l.P, E: Infinity, start: l.start, splice };
  const all = [...l.pieces.map((p) => Object.assign(p, { splice: (from, cut, put) => { p.text = p.text.slice(0, from) + put + p.text.slice(from + cut); } })), box];
  // Where only the space he was cut at is between it and the one before, the
  // space is neither's.
  const joins = all.map((r, i) => i > 0 && r.start === 0 && blank(l.T.slice(all[i - 1].E, r.P)));
  let mine = all.findIndex((r) => a >= r.P && a < r.E);
  if (mine < 0) mine = all.findIndex((r, i) => a < r.P && (b > r.P || (joins[i] && a >= all[i - 1].E)));
  all.forEach((r, i) => {
    const { P, E } = r;
    if (a >= E) return;
    if (i === mine && a >= P) r.splice(r.start + a - P, Math.min(b, E) - a, e.put);
    else if (i === mine) { r.splice(r.start, Math.max(0, Math.min(b, E) - P), e.put + l.T.slice(b, P)); r.P = a; }
    else if (b <= P) r.P += grew;
    else { r.splice(r.start, Math.min(b, E) - P, ""); r.P = a + n; }
    r.E = E <= b ? a + n : E + grew;
    const space = joins[i] ? /^\s*/.exec(T.slice(r.P, r.E))[0].length : 0;
    if (space) { r.splice(r.start, space, ""); r.P += space; }
  });
  l.T = T; l.P = box.P;
}
