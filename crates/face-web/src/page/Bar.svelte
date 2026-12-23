<!--
  The open card's head: its chat's dot, its name (renamed where it is: a
  double click, then Enter), the task it belongs to one click away, how full
  its context is, and closing it. A click on how full opens the mix below:
  what the context holds, by kind, and the log as the exact context the model
  was sent ("As sent"); Find opens the box that finds words in it (`Find.svelte`). Mounted for each card it opens (`buildPanel`, card.js)
  and unmounted once it has closed, so a rename, the mix and its context die
  with it.
-->
<script module>
  // What a context holds: its token count after its last response, split by
  // what each part of the context is, in proportion to its size (an estimate:
  // the provider counts only the whole). A thinking block's size includes its
  // signature, which grows with the whole thinking, not just the summary shown.
  const MIX = [
    ["system", "System prompt", "#141413"], ["tools", "Tool definitions", "#6b6a64"],
    ["mandate", "Mandate and brief", "#a19f96"], ["max", "Your words", "#7a1f22"],
    ["notes", "Harness notes", "#c9c4b4"], ["said", "Its words", "#4f6d8a"],
    ["thinking", "Its thinking", "#b8a1c9"], ["calls", "Its tool calls", "#8aa1b8"],
    ["results", "Tool results", "#6c8f5e"],
  ];
  const noMix = () => Object.fromEntries(MIX.map(([k]) => [k, 0]));
  // Mix `m` with the entries of `chain` added.
  function weigh(m, chain) {
    // A thinking block runs about 5 characters a token, signature included;
    // the rest of a context about 2.7 (measured on the work brain, Dec 2026).
    const size = (b) => b.type === "image" ? 6000
      : b.type === "thinking" || b.type === "redacted_thinking" ? JSON.stringify(b).length * 2.7 / 5
      : JSON.stringify(b).length;
    for (const e of chain) {
      if (e.role === "root") { m.system += e.system.bytes ?? 0; m.tools += e.tools.bytes ?? 0; continue; }
      // What a read left out of its tool results, as the model saw it.
      m.results += leftOut(e);
      blocksOf(e).forEach((b, k) => {
        const who = e.role === "user" ? (e.by || [])[k]?.by || "harness" : null;
        const into = b.type === "tool_result" ? "results" : b.type === "tool_use" ? "calls"
          : b.type === "thinking" || b.type === "redacted_thinking" ? "thinking"
          : e.role === "assistant" ? "said" : who === "max" || who === "prompt" ? "max"
          : who === "mandate" || who === "brief" ? "mandate" : "notes";
        m[into] += size(b);
      });
    }
    return m;
  }
</script>

<script>
  import { onMount, tick } from "svelte";
  import { ICONS, kTokens } from "./base.js";
  import { refocus } from "./camera.js";
  import { closeNode, go, NEW, rename } from "./card.js";
  import { dot } from "./draw.js";
  import Find from "./Find.svelte";
  import { hoverable } from "./hover.js";
  import { blocksOf, leftOut, readOn } from "./log.js";
  import { shown } from "./shown.svelte.js";

  // `onExact(on)` draws the log as sent, or marked up again.
  let { id, onExact } = $props();
  const t = $derived(shown.open?.id === id ? shown.open : null);
  const parent = $derived(t && shown.openParent);
  const full = $derived(t?.tokens && t.window ? Math.min(1, t.tokens.context / t.window) : 0);

  let mini, title, editing = $state(false), mixOpen = $state(false), exact = $state(false);
  onMount(() => hoverable(mini, () => id));
  $effect(() => dot(mini, t));
  // Set here, not as markup, so what Max types while renaming is his alone;
  // written only when it differs, so a row that changes something else
  // leaves the name, and a selection in it, alone.
  $effect(() => {
    const name = named ?? (id === NEW ? "New chat" : t?.name ?? "");
    if (!editing && title.textContent !== name) title.textContent = name;
  });

  let named = $state(null); // the name he gave it, until the brain has taken it
  let was = ""; // its name when he began renaming it: its agent may name it meanwhile
  function startRename() {
    if (!t || editing) return;
    editing = true;
    was = title.textContent.trim();
    title.contentEditable = "plaintext-only";
    title.focus();
    getSelection().selectAllChildren(title);
  }
  async function endRename(keep) {
    const name = title.textContent.trim(), task = t;
    // Before the name stops being editable, which blurs it, and a blur keeps it.
    editing = false;
    title.removeAttribute("contenteditable");
    if (!keep || !task || !name || name === was) return;
    named = name;
    await rename(task, name);
    if (named === name) named = null;
  }
  function renameKeys(e) {
    if (e.key === "Enter") { e.preventDefault(); endRename(true); }
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); endRename(false); }
  }

  // Closed when a touch that began on it lifts on it or just beside it,
  // however far a thumb slid between (its `touch-action` keeps the browser
  // from taking that for a scroll), not at its click: a tap that stops the
  // log's fling gets no click. A mouse or a key closes it with its click.
  const BESIDE = 10;  // px
  let lifted = -Infinity;
  const tapUp = (e) => {
    if (e.pointerType === "mouse") return;
    const r = e.currentTarget.getBoundingClientRect();
    if (e.clientX < r.left - BESIDE || e.clientX > r.right + BESIDE || e.clientY < r.top - BESIDE || e.clientY > r.bottom + BESIDE) return;
    lifted = e.timeStamp;
    closeNode();
  };

  // The context's mix, read while it shows: once, then what each move of
  // its head adds. A read that closing the card or the mix, or the head
  // moving again, overtakes is given up.
  const head = $derived(t?.head);
  let weighed = $state.raw(null); // { head, last, mix }: the context weighed, to entry `last`
  $effect(() => {
    if (!mixOpen || !head || weighed?.head === head) return;
    const abort = new AbortController();
    let w = weighed && { ...weighed, mix: { ...weighed.mix } };
    readOn(head, w?.last, abort.signal, (entries, fresh) => {
      if (fresh || !w) w = { mix: noMix() };
      weigh(w.mix, entries);
      w.last = entries.at(-1)?.id ?? w.last;
    }).then((ok) => { if (ok) weighed = { ...w, head }; });
    return () => abort.abort();
  });
  const mix = $derived(weighed?.mix);
  const total = $derived(mix ? Object.values(mix).reduce((a, b) => a + b, 0) || 1 : 1);
  const tokens = $derived(t?.tokens?.context || 0);
  let finding = $state(false), box = $state();
  export function find() { finding = true; tick().then(() => box.focus()); }
  export function closeFind() {
    if (!finding) return false;
    finding = false;
    return true;
  }
  // Closes the mix; false if it was not open (Escape, newchat.js).
  export function closeMix() {
    if (!mixOpen || !t?.tokens) return false;
    mixOpen = false;
    return true;
  }
</script>

<div class="bar">
  <button class="mini" type="button" bind:this={mini} onclick={refocus} aria-label="Show it on the map"></button>
  <!-- svelte-ignore a11y_no_static_element_interactions: the name is text, renamed by a double-click as a shortcut; it is a control only while being renamed, when it is contenteditable and takes the keys -->
  <span class="title" bind:this={title} title={t ? "Double-click to rename" : ""} ondblclick={startRename} onkeydown={renameKeys} onblur={() => { if (editing) endRename(true); }}></span>
  {#if parent}
    <button class="up" type="button" title="Open {parent.name}" onclick={() => go(parent.id)}>↑ {parent.name}</button>
  {/if}
  {#if head}
    <button class="icon seek" type="button" aria-label="Find in this chat" title="Find in this chat (Ctrl+F)" onclick={() => { if (!closeFind()) find(); }}><svg viewBox="0 0 24 24">{@html ICONS.find}</svg></button>
  {/if}
  <button class="ctx" class:high={full > .8} type="button" hidden={!t?.tokens} onclick={() => { mixOpen = !mixOpen; }}
    title={t?.tokens ? `${kTokens(t.tokens.context)} of ${kTokens(t.window)} context: what it holds` : ""}>
    <i><b style:width="{Math.max(2, Math.round(full * 100))}%"></b></i>
  </button>
  <button class="x" type="button" aria-label="Close" title="Close (Esc)"
    onpointerup={tapUp}
    onclick={(e) => { if (e.timeStamp - lifted > 1000) closeNode(); }}></button>
</div>
<div class="mix" hidden={!mixOpen || !t?.tokens}>
  {#if mix}
    <div class="sum" title="After its last response">
      <span>Context <b>{kTokens(tokens)}</b> of {kTokens(t.window)}, {Math.round(full * 100)}%</span>
      <span>Output <b>{kTokens(t.tokens?.output)}</b></span>
    </div>
    <div class="stack">
      {#each MIX as [k, label, colour] (k)}
        {#if mix[k]}<b style:width="{(mix[k] / total) * 100}%" style:background={colour} title={label}></b>{/if}
      {/each}
    </div>
    <table><tbody>
      {#each MIX as [k, label, colour] (k)}
        {#if mix[k]}
          <tr>
            <td><i style:background={colour}></i>{label}</td>
            <td class="n">≈{kTokens(Math.round(tokens * mix[k] / total))}</td>
            <td class="n">{Math.round(mix[k] / total * 100)}%</td>
          </tr>
        {/if}
      {/each}
    </tbody></table>
    <button class="btn" class:armed={exact} type="button" title="The log as the exact context the model was sent"
      onclick={() => { exact = !exact; onExact(exact); }}>As sent</button>
  {/if}
</div>
{#if finding}<Find bind:this={box} {id} close={closeFind} />{/if}
