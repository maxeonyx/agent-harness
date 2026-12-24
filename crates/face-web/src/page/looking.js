import { el, fail, parse } from "./base.js";

// ─── What Max was looking at as he said something ──────────────────────────
// A part of his words, `{type: "text", text}`, may say what filled his
// window as he said it, under one key, `on`: `{picture, alt, nth, of}`, a
// picture of the chat's page, or `{page, title, showing}`, a page an agent
// built. The brain tells the agent (crates/program/src/looking.rs), and no
// other reader needs to know it.

// Whether two parts, or what they were on, are of the same thing.
export const sameOn = (a, b) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);
// The part `text` said on `on`: with nothing open, as it always was.
export const saidOn = (text, on) => ({ type: "text", text, ...(on ? { on } : {}) });
// What `on` is, small, for beside the words said on it.
export function thumb(on) {
  if (!on.picture) {
    const page = el("span", "on", on.showing || on.title || on.page);
    page.title = [on.title, on.page].filter(Boolean).join(", ");
    return page;
  }
  const img = el("img", "on");
  img.loading = "lazy";
  img.onerror = () => fail("loading a picture the brain holds", `${img.src} did not load`);
  img.src = `/picture/${on.picture}`;
  img.alt = img.title = on.alt;
  return img;
}
// The words of what he sent, which may be content blocks.
export function saidIn(text) {
  const parts = parse(text);
  const his = Array.isArray(parts) && parts.length > 0 && parts.every((p) => typeof p?.type === "string");
  return his ? parts.filter((p) => p.type === "text").map((p) => p.text).join("\n\n") : text;
}
