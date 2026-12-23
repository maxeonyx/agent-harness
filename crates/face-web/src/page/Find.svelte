<!--
  The open chat's find box, under its head: what he looks for, which match he
  is on of how many, and the way to the one before or after. It starts at the
  newest and Enter goes back through the chat, since what he looks for is
  behind him. Searched again when the chat has moved on since (find.js).
-->
<script>
  import { onDestroy } from "svelte";
  import { ICONS, panel, scrollEl } from "./base.js";
  import { mark, redrawn, search, show } from "./find.js";
  import { logState } from "./log.js";

  let { id, close } = $props();
  let input, words = $state(""), found = $state.raw(null), at = $state(0), how = $state("");
  // The search or the way to a match still wanted: each overtakes the last.
  let abort = new AbortController(), later = 0, sought = "", going = 0;
  onDestroy(() => { clearTimeout(later); abort.abort(); going++; mark(); });

  export function focus() {
    input.focus();
    input.select();
  }
  function typed() {
    clearTimeout(later);
    later = setTimeout(() => look(), 200);
  }
  const placeOf = (n) => found.places.findLast((p) => p.from <= n);
  // Searches, and goes `by` on from the match he was on, if it is still one, or
  // to the newest.
  async function look(by = 0) {
    clearTimeout(later);
    abort.abort();
    going++;
    abort = new AbortController();
    const { signal } = abort, q = sought = words.trim(), was = found?.total ? placeOf(at) : null, k = was ? at - was.from : 0;
    if (!q) { found = null; how = ""; mark(); return; }
    how = "Searching…";
    const got = await search(q, signal);
    if (signal.aborted) return;
    how = got ? "" : "The search failed";
    found = got;
    if (!got?.total) { mark(); return; }
    const same = was && got.places.find((p) => p.entry === was.entry && p.at === was.at && p.use === was.use);
    await to(same ? same.from + Math.min(k, same.n - 1) + by : got.total - 1);
  }
  async function to(n) {
    at = (n + found.total) % found.total;
    const p = placeOf(at), mine = ++going, slow = setTimeout(() => { how = "Going there…"; }, 250);
    const there = await show(found, p, at - p.from, words, () => mine === going);
    clearTimeout(slow);
    if (mine !== going) return;
    if (!there && redrawn(found)) await look();
    else how = there ? "" : "It could not be shown";
  }
  // Words not looked for yet are, first.
  async function step(by) {
    if (!found || sought !== words.trim()) await look();
    else if (redrawn(found) || found.head !== logState?.live?.head) await look(by);
    else if (found.total) await to(at + by);
  }
  function keys(e) {
    if (e.key === "Enter") { e.preventDefault(); step(e.shiftKey ? 1 : -1); }
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); done(); }
  }
  // Closed, the keyboard is back where it was: in the reply box, or the chat.
  function done() {
    close();
    const box = matchMedia("(pointer: coarse)").matches ? null : panel.querySelector(".compose textarea");
    (box ?? scrollEl).focus({ preventScroll: true });
  }
</script>

<div class="find" role="search" data-chat={id}>
  <input type="text" enterkeyhint="search" autocomplete="off" spellcheck="false" placeholder="Find in this chat" aria-label="Find in this chat" bind:this={input} bind:value={words} oninput={typed} onkeydown={keys}>
  <span class="n" role="status" title="Everything said in this chat, and what its tools were given and returned, back to its start. Not its system prompt.">{how || (found ? found.total ? `${at + 1} of ${found.total}` : "None in this chat" : "")}</span>
  <button class="icon" type="button" aria-label="The match before" title="The match before (Enter)" disabled={!found?.total} onclick={() => step(-1)}><svg viewBox="0 0 24 24">{@html ICONS.send}</svg></button>
  <button class="icon" type="button" aria-label="The match after" title="The match after (Shift+Enter)" disabled={!found?.total} onclick={() => step(1)}><svg viewBox="0 0 24 24">{@html ICONS.down}</svg></button>
  <button class="x" type="button" aria-label="Close find" title="Close (Esc)" onclick={done}></button>
</div>
