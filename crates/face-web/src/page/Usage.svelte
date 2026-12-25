<!--
  The plan's usage, at the left of the bar under the map. The gauges are one
  button: a click asks the provider for a reading, a call Max makes like any
  other, settled in band. Hovering or focusing them shows each window and how
  fresh the numbers are, and which chats used what this harness did of each.
  While the account is limited they read only when it
  lifts; while the harness is signed out or its login refused, a button to sign in stands in their
  place.
-->
<script>
  import { capital, clock, fail, getJson, when } from "./base.js";
  import { now } from "./clock.js";
  import { shown } from "./shown.svelte.js";
  import { act, digest } from "./tab.js";

  const pct = (f) => f == null ? "?" : `${Math.round(f * 100)}%`;
  const resets = (ms) => {
    if (ms == null) return "";
    return new Date(ms).toDateString() === new Date(now()).toDateString() ? `Resets ${clock(ms)}` : `Resets ${when(ms)}`;
  };
  const windowName = (n) => ({ five_hour: "5-hour", seven_day: "Weekly", seven_day_opus: "Weekly Opus", seven_day_sonnet: "Weekly Sonnet" })[n] ?? capital(n).replaceAll("_", " ");
  const GAUGES = [["5h", "five_hour"], ["7d", "seven_day"]];

  const usage = $derived(shown.usage);
  const windows = $derived(Object.entries(usage?.windows ?? {}));
  // This tab's click until the view shows the call, and why the brain refused it.
  let asked = $state(false), refused = $state(null);
  const busy = $derived(asked || !!usage?.refreshing);
  const failed = $derived(refused || usage?.failed);
  async function refresh() {
    if (asked || usage?.refreshing || !shown.brain) return;
    asked = true; refused = null;
    const why = await act((at) => ({ Call: [`${at}.0`, { Made: {
      caller: { Max: { limb: shown.brain, chat: null } }, tool: "usage", input: digest("{}"), expects: [],
    } }] }), ["{}"]);
    refused = why && `Could not ask for a reading: ${why}`;
    asked = false;
  }

  // Which chats used what this harness did, asked for as he looks: the
  // largest few, and the rest as one.
  const MOST = 5;
  let used = $state([]);
  const look = async () => { used = await getJson("/used", "reading what used the plan", used); };
  const chats = $derived.by(() => {
    const named = used.filter((c) => c.name && Math.max(c.five_hour, c.seven_day) >= .005).slice(0, MOST);
    const rest = used.filter((c) => !named.includes(c)), sum = (of) => rest.reduce((n, c) => n + c[of], 0);
    return rest.length ? [...named, { name: rest.length > 1 ? `${rest.length} more` : rest[0].name, five_hour: sum("five_hour"), seven_day: sum("seven_day") }] : named;
  });

  // Signing the harness in to claude.ai, when it is not: every task waits
  // until it is. The button posts `/login` from a new tab, which begins a
  // sign-in and goes on to claude.ai, and at the same time opens a box here
  // for the code claude.ai shows; pasting it finishes the sign-in. A post, as
  // beginning one forgets any sign-in already begun.
  const signIn = $derived(shown.holdKind === "signedOut" ? "Signed out" : shown.refused ? "Login refused" : null);
  let codeBox, code = $state(""), said = $state("");
  async function finishSignIn() {
    if (!code.trim()) return;
    said = "Signing in…";
    const r = await fetch(`/login?code=${encodeURIComponent(code.trim())}`, { method: "POST" }).catch((e) => e);
    if (r.ok) return codeBox.close();
    said = r instanceof Response ? await r.text().catch((e) => String(e)) : String(r);
  }
  // The box is the page's, not the bar's, so it shows over an open card too.
  const toBody = (node) => { document.body.append(node); return () => node.remove(); };
</script>

<span id="usage" role="group" class:busy class:signed-out={signIn} onpointerenter={look} onfocusin={look}>
  <button class="gauges" aria-label="Plan usage" aria-describedby="usage-card" onclick={() => refresh().catch((e) => fail("asking for a usage reading", e))}>
    {#if shown.holdKind === "limited"}
      <span class="limited">100% until {when(shown.holdUntil)}</span>
    {:else if shown.holdKind === "capped"}
      <span class="limited">At your cap until {when(shown.holdUntil)}</span>
    {:else}
      {#each GAUGES as [label, name] (name)}
        {@const f = usage?.windows?.[name]?.used}
        <span class="gauge" class:high={f > .8}>{label}<i><b style:width="{Math.round((f || 0) * 100)}%"></b></i><span class="pc">{pct(f)}</span></span>
      {/each}
    {/if}
  </button>
  <div class="pop" id="usage-card">
    {#if windows.length > 0}
      <table><tbody>
        {#each windows as [name, x] (name)}
          <tr><td>{windowName(name)}</td><td class="n">{pct(x.used)}</td><td>{usage.cap?.[name] == null ? "" : `Cap ${usage.cap[name]}%`}</td><td>{resets(x.resets)}</td></tr>
        {/each}
      </tbody></table>
    {/if}
    {#if chats.length > 0}
      <table class="used">
        <thead><tr><th>Share of use here</th><th>5-hour</th><th>Weekly</th></tr></thead>
        <tbody>
          {#each chats as c (c)}
            <tr><td>{c.name}</td><td class="n">{pct(c.five_hour)}</td><td class="n">{pct(c.seven_day)}</td></tr>
          {/each}
        </tbody>
      </table>
    {/if}
    <div class="foot"><span class={busy || failed ? "stale" : ""}>{usage?.at ? `As of ${clock(usage.at)}` : "No reading yet"}</span>{busy ? "Refreshing…" : "Click to refresh"}</div>
    {#if failed && !busy}<div class="failed">{failed}</div>{/if}
  </div>
  <form class="sign-in" method="post" action="/login" target="_blank" rel="noopener" title={shown.refused ? "Anthropic refuses the login (401). It is asked again each minute; signing in again may mend it" : "Not signed in to claude.ai, so work waits"}
    onsubmit={() => { code = ""; said = ""; codeBox.showModal(); }}>
    <button>{signIn} · Sign in</button>
  </form>
</span>

<dialog class="sign-in-box" bind:this={codeBox} {@attach toBody}>
  <form onsubmit={(e) => { e.preventDefault(); finishSignIn(); }}>
    <b>Sign in to claude.ai</b>
    <p>Approve the sign-in in the tab that opened, then paste the code it shows here.</p>
    <input placeholder="Paste the code" autocomplete="off" bind:value={code} oninput={(e) => { if (e.inputType === "insertFromPaste") finishSignIn(); }}>
    <div class="said">{said}</div>
    <div class="actions"><button type="button" onclick={() => codeBox.close()}>Cancel</button><button>Sign in</button></div>
  </form>
</dialog>
