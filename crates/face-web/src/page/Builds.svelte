<!--
  Which build runs: a quiet line beside the usage, the commit the brain runs;
  while a new build checks its gate, with the face read-only, it says so, and
  limbs still on the build before say so until they move. What a machine
  can't do, such as while its keyring waits for his password, comes before
  either, by its first sentence. Hovering it shows
  all of that as a table.
-->
<script>
  import { shown } from "./shown.svelte.js";

  const old = $derived(shown.superseded ?? []);
  const faults = $derived(shown.faults ?? []);
  const checking = $derived(shown.checking);
  const rows = $derived([
    ["Build", shown.source || "Unknown"],
    ...faults.map((f) => [`On ${f.limb}`, f.text]),
    ...checking ? [["Checking", `${checking}: what you send waits here until a build opens`]] : [],
    ...old.length ? [["On the old build", old.join(", ")]] : [],
  ]);
</script>

<!-- Focusable so a keyboard shows its table, as hovering does. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<span class="build" tabindex="0">
  <span>{(shown.source || "").replace(/^(\w{7})\w*/, "$1")}</span>
  <span class="now" class:fault={faults.length}>{faults.length ? faults[0].text.split(". ")[0] : checking ? `Checking build ${checking.slice(0, 7)}`
    : old.length ? `${old.length} limb${old.length > 1 ? "s" : ""} behind` : ""}</span>
  <div class="pop"><table><tbody>
    {#each rows as [k, x] (k + x)}<tr><td>{k}</td><td>{x}</td></tr>{/each}
  </tbody></table></div>
</span>
