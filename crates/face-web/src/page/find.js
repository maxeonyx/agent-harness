import { $, bare, getJson } from "./base.js";
import { centre, logState, reach, showAll } from "./log.js";

// ─── Finding words in the open chat ───────────────────────────────────────
// The brain searches everything the chat's log draws, drawn now or not
// (`find.rs`): the contexts its compactions replaced and its folded calls
// included. It answers with places, each a part of an entry and how many
// matches it holds; the page draws that part and marks the match in it. The
// chat's live end, which is in no context yet, is searched here.

// A place: `through`, the carries to go through to its context; its entry;
// the part of it (`at`, as find.rs's `At`, or "tail"); the tool use it is in;
// how many matches it holds (`n`), and how many come before it (`from`).
/** @typedef {{ through: string[], entry: string, at: string, use: string | null, n: number, from: number }} Place */

// Every place of the open chat that holds `words`, in the order it is read,
// how many matches in all, and the log they are places of, as it is drawn now
// (`live`, up to `head`); null if the read fails or is given up.
export async function search(words, signal) {
  const s = logState, pattern = patternOf(words);
  if (!s || !pattern) return null;
  const live = s.live, head = live?.head;
  const got = await getJson(`/find/${s.id}?q=${encodeURIComponent(words)}&head=${head ?? ""}`, `finding ${JSON.stringify(words)} in the chat`, null, { cache: "no-store", signal });
  if (!got || logState !== s) return null;
  const through = (c) => { const up = got.contexts[c]; return up ? [...through(up[0]), up[1]] : []; };
  const paths = got.contexts.map((_, c) => through(c)), tail = matches([s.tail], pattern).length;
  const places = /** @type {Place[]} */ ([]);
  let total = 0;
  const add = (p) => { places.push({ ...p, from: total }); total += p.n; };
  // As sent, the log is the chat's own context alone.
  for (const [c, entry, at, use, n] of got.places) if (!s.exact || c === 0) add({ through: paths[c], entry, at, use, n });
  if (tail > 0) add({ through: [], entry: "", at: "tail", use: null, n: tail });
  return { places, total, live, head };
}

// Whether the log has been drawn afresh since `found` was: a compaction
// landed, so its places are elsewhere.
export const redrawn = (found) => found.live !== logState?.live;
// Match `k` of place `p` of `found` drawn, marked and brought to the middle of
// the view; false if it can't be drawn, or it is no longer `wanted`.
export async function show(found, p, k, words, wanted) {
  const s = logState, pattern = patternOf(words);
  // A log drawn afresh goes back to where he was, unless he is on his way
  // elsewhere by then, as he is now.
  await s?.landing;
  if (!s || !pattern || redrawn(found) || !wanted()) return false;
  s.at = null; s.off = undefined;
  s.follow = false;
  const chunk = p.at === "tail" ? s.tail : await reach(s, p.through, p.entry);
  const path = s.path;
  if (!chunk) return false;
  const roots = s.exact || p.at === "tail" ? [chunk] : await opened(p, chunk);
  if (logState !== s || s.path !== path || redrawn(found) || !wanted()) return false;
  const all = matches(roots, pattern), one = all[Math.min(k, all.length - 1)];
  if (one) for (let n = one.startContainer.parentElement; n && n !== chunk.parentElement; n = n.parentElement) unfold(n);
  mark(all, one);
  centre(one ?? roots[0] ?? chunk);
  return true;
}
// Marks matches `all`, and `one` of them, the one he is on, more strongly:
// none to clear them. Browsers without highlights scroll to it all the same.
export function mark(all = [], one = null) {
  if (!("highlights" in CSS)) return;
  CSS.highlights.set("find", new Highlight(...all));
  CSS.highlights.set("find-here", new Highlight(...one ? [one] : []));
}

// The elements that draw the part of an entry place `p` names, opened. The
// result of a call is in the call's own row, wherever that is drawn.
async function opened(p, chunk) {
  const near = chunk.closest(".replaced, .compaction") ?? chunk.parentElement;
  if (p.at === "thought") return [...near.querySelectorAll(`.thought[data-of="${p.entry}"]`)];
  if (p.at === "cut") return [...chunk.querySelectorAll(":scope > .cut")];
  if (p.at === "words") {
    // What it carried, one row.
    for (const row of chunk.querySelectorAll(":scope > .fold > .row:not([data-use])")) if (!row.classList.contains("expanded")) row.open(true);
    return [chunk];
  }
  const row = $(`.row[data-use="${p.use}"]`, near);
  if (!row) return [chunk];
  if (p.at === "summary") return [$(".sum", row) ?? row];
  if (!row.classList.contains("expanded")) row.open(true);
  await row.whole;
  if (p.at === "input") return [$(":scope > .detail", row).firstElementChild];
  if ($(":scope > .detail .hole", row)) { await showAll(p.entry); await row.whole; }
  for (const m of row.members?.children ?? []) m.show?.();
  return [...row.querySelectorAll(":scope > .detail > :not(:first-child), :scope > .members .prose")];
}
// `node` open, if it is something that folds or is cut short.
function unfold(node) {
  node.classList.remove("folded");
  if (node.tagName === "DETAILS") node.open = true;
  if (node.cutShort) node.classList.add("full");
}

// What in bare text matches `words`, as find.rs's `matcher`; null for none.
function patternOf(words) {
  const each = bare(words).trim().split(/\s+/).map((w) => w.replace(/[\\^$.*+?()[\]{}|/]/g, "\\$&"));
  return each[0] ? new RegExp(each.join("\\s+"), "gu") : null;
}
// What the page draws beside an entry's own words, and what of it is another place.
const NOT_WORDS = "button, .meta, .versions, .moves, .compaction, .thought, .row[data-use], .fold > .head, .source, .stopped, .who, .k, .hole";
const INLINE = new Set("A ABBR B BDO CITE CODE DEL DFN EM I INS KBD MARK Q S SAMP SMALL SPAN STRONG SUB SUP TIME TT VAR".split(" "));
const blockOf = (n) => { while (INLINE.has(n.tagName)) n = n.parentElement; return n; };
// The ranges of `roots` that match `pattern`, none across two blocks.
function matches(roots, pattern) {
  const out = /** @type {Range[]} */ ([]);
  for (const root of roots) {
    const nodes = [], starts = [];
    let text = "", block = null;
    const walk = document.createTreeWalker(root, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT, (n) =>
      n.nodeType === Node.TEXT_NODE ? NodeFilter.FILTER_ACCEPT : /** @type {Element} */ (n).matches(NOT_WORDS) ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_SKIP);
    for (let n; (n = walk.nextNode());) {
      const of = blockOf(n.parentElement);
      if (block && of !== block) text += "\0";
      block = of;
      nodes.push(n); starts.push(text.length);
      text += n.nodeValue;
    }
    // Where in `text` each letter of it bare comes from; a match holds its
    // letters' marks.
    const from = /** @type {number[]} */ ([]);
    let looked = "", last = 0;
    for (const c of text) {
      const letters = bare(c);
      looked += letters;
      for (let k = 0; k < letters.length; k++) from.push(last);
      last += c.length;
    }
    from.push(last);
    // The node holding offset `at`, looked for on from the last one's.
    let i = 0;
    const point = (at) => { while (i + 1 < nodes.length && starts[i + 1] <= at) i++; return i; };
    for (const m of looked.matchAll(pattern)) {
      let next = m.index + m[0].length;
      while (from[next] === from[next - 1]) next++;
      const range = document.createRange(), first = from[m.index], end = from[next], a = point(first);
      range.setStart(nodes[a], first - starts[a]);
      const b = point(end - 1);
      range.setEnd(nodes[b], end - starts[b]);
      out.push(range);
    }
  }
  return out;
}
