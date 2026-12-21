import { Lexer } from "marked";
import { proseHtml } from "./base.js";

// ─── Streamed Markdown, drawn a block at a time ──────────────────────────
// A reply streams in as text that only grows, and its Markdown is a run of
// blocks: paragraphs, lists, code, headings. Once another block follows
// one, nothing written after changes it, so each finished block is drawn
// once, appended to `node`, and handed to `finished` (its nodes), and only
// the last block, the one still being written, is drawn again as more
// comes. A draw reads only the text from that block's start, so it costs
// that block, whatever the reply's length. A block is drawn on its own, so
// a reference link defined in another block is drawn as its text; the
// reply's entry, which replaces the live text once it lands, is drawn
// whole.
//
// `draw(text, open)` takes the whole text so far; with `open` false the
// last block is not drawn (Max is far from it), until a draw with it true.
// `end(text)` hands the last block to `finished` too, as the stream ends.
// `reset()` empties it, for a text that starts again.
export function streamed(node, finished) {
  // What is not yet drawn as finished blocks, as marked reads text (CR LF
  // and CR as LF, leading tabs as spaces), the length of the text it has
  // read, and the nodes of the last block as drawn.
  let rest = "", seen = 0, writing = [];
  const template = document.createElement("template");
  const nodes = (raw) => { template.innerHTML = proseHtml(raw); return [...template.content.childNodes]; };
  const take = (text) => {
    // A CR at the end waits for the LF that may follow it.
    const end = text.endsWith("\r") ? text.length - 1 : text.length;
    rest = (rest + text.slice(seen, end)).replace(/\r\n|\r/g, "\n")
      .replace(/^( *)(\t+)/gm, (_, lead, tabs) => lead + "    ".repeat(tabs.length));
    seen = end;
    // Every block but the last is finished. marked's raws are the text's
    // own, block after block, except where it folds one into another (a
    // link's definition), where what follows stays unfinished.
    const blocks = new Lexer().blockTokens(rest, []), last = blocks.findLastIndex((b) => b.type !== "space");
    const done = [];
    let at = 0;
    for (let i = 0; i < last && rest.startsWith(blocks[i].raw, at); i++) {
      at += blocks[i].raw.length;
      if (blocks[i].type !== "space") done.push(blocks[i].raw);
    }
    rest = rest.slice(at);
    return done;
  };
  const draw = (text, open) => {
    const done = take(text);
    if (done.length) for (const n of writing.splice(0)) n.remove();
    for (const raw of done) {
      const drawn = nodes(raw);
      node.append(...drawn);
      finished(drawn);
    }
    if (!open) return;
    for (const n of writing) n.remove();
    writing = nodes(rest);
    node.append(...writing);
  };
  return {
    draw,
    end(text) {
      draw(text, false);
      if (rest.trim()) finished(nodes(rest));
    },
    reset() {
      rest = "";
      seen = 0;
      writing = [];
      node.replaceChildren();
    },
  };
}
