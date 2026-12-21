<!--
  Which build runs: a quiet line beside the usage, the commit the brain runs,
  and while a relaunch is in play, how it stands: a build checking its gate,
  with the face read-only, then under way, or how it ended: opened, refused at
  rehearsal, failed its gate, or went back, and why. Limbs still on the build
  before say so until they move. Hovering it shows all of that as a table.
-->
<script>
  import { shown } from "./shown.svelte.js";

  const r = $derived(shown.relaunch);
  const old = $derived(shown.superseded ?? []);
  const checking = $derived(shown.checking);
  const now = $derived(
    checking ? `Checking build ${checking.slice(0, 7)}`
    : r?.stage === "under way" ? "Relaunching…"
    : r ? r.stage[0].toUpperCase() + r.stage.slice(1)
    : "");
  const rows = $derived([
    ["Build", shown.source || "Unknown"],
    ...checking ? [["Checking", `${checking}: what you send waits here until a build opens`]]
      : r && r.stage !== "under way" ? [[now, r.why || ""]] : [],
    ...old.length ? [["On the old build", old.join(", ")]] : [],
  ]);
</script>

<!-- Focusable so a keyboard shows its table, as hovering does. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<span class="build" class:back={!checking && !!r && r.stage !== "under way" && r.stage !== "opened"} tabindex="0">
  <span>{(shown.source || "").replace(/^(\w{7})\w*/, "$1")}</span>
  <span class="now">{old.length && !now ? `${old.length} limb${old.length > 1 ? "s" : ""} behind` : now}</span>
  <div class="pop"><table><tbody>
    {#each rows as [k, x] (k)}<tr><td>{k}</td><td>{x}</td></tr>{/each}
  </tbody></table></div>
</span>
