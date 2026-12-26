// What a brain's log lines say, for the readers of a brain's health:
// `dev/signals` (a brain's log by build) and `dev/drive.mjs` (a test
// brain's log, failing a demo on what it says).

// Only the lines that can carry a signal: journalctl takes it as a filter.
export const wanted = String.raw`^(harness-brain|harness-store|thread '|limb \S+: |\S+\.service: (Failed|Main process exited|Killing)|\s*[0-9.]+s \S+ {2}.*( request failed| failing: | is past its deadline))`;

// Lines the brain and its limbs write in the ordinary course of things,
// not errors: shutting down, handing over, keeping a seed, sweeping what was redacted, a tab's health report, a limb's
// link ending with its brain, by a reset too; and systemd's account of a
// relaunch, which hands the unit from one process to the next; and a step of the
// brain's loop that waited long for the disk or the CPU, or computed for less than
// a second, which may be the machine's doing (crates/brain/src/laps.rs); and the
// face refusing a name another site could point here, which tells whoever asked. A limb's `superseded by build` lines are
// not among them: each says why it cannot move onto the new build.
const ordinary = /^(harness-brain: (shut down|stopped for good, so its limbs stop too|SIG\w+(: shutting down| again: stopping now)|handed over|kept a seed of its state in |gave up a seed of its state |swept |page health in tab |held up for |the face refused ".*", asked for |everyone waited while it computed for 0\.)|harness-store: .*: stored the record after |limb \S+: (its link ended$|the link: Connection reset by peer |(the limb ended; the last thing it said: )?harness-limb: SIG\w+: shutting down)|\S+\.service: (Sent signal |Supervising process |Consumed ))/;

// Where a panic was, from its line; undefined for any other line.
export function panic(text) {
  return /^(?:limb \S+: )?thread '.*' (?:\(\d+\) )?panicked at (.+?):?$/.exec(text)?.[1];
}

// What one line says: { kind, signature, unit?, example }, a build opening
// ({ opened }), or nothing. `next` is the line after it, a panic's message.
// The kinds: page error, panic, refusal (a 4xx the provider sent, but for
// sign-in's 401 and the rate's 429), provider error, task failure, storage
// (a record that waits to be stored, a panic over one that cannot be, a seed
// not kept, old seeds not deleted), and
// error line (anything else the brain, a limb or systemd said).
export function classify(text, next) {
  const opened = /^harness-brain (\S+)$/.exec(text);
  if (opened !== null) return { opened: opened[1] };
  const where = panic(text);
  if (where !== undefined) {
    const kind = /^harness-brain: cannot store /.test(next ?? "") ? "storage" : "panic";
    return { kind, signature: `${kind === "storage" ? "panicked at " : ""}${where}`, example: `panicked at ${where}: ${next ?? ""}` };
  }
  const page = /^harness-brain: page error in tab \S+(?: at \S+)? while (.*?): (.*)$/.exec(text);
  if (page !== null) return { kind: "page error", signature: shape(page[2]), example: `while ${page[1]}: ${page[2]}` };
  const fact = /^\s*[0-9.]+s \S+ {2}(.*)$/.exec(text)?.[1];
  if (fact !== undefined) {
    // A call's line ends in its agent's words on it, which may say anything.
    if (/^.*?'s \S+( `[^`]*`)? made /.test(fact)) return undefined;
    const request = /^.*?: request failed(?:, (\d+))?: (.*)$/.exec(fact);
    if (request !== null) {
      const status = request[1] === undefined ? null : Number(request[1]);
      const refusal = status !== null && status >= 400 && status < 500 && status !== 401 && status !== 429;
      return { kind: refusal ? "refusal" : "provider error", signature: `${status ?? "-"}: ${shape(request[2])}`, example: fact };
    }
    const failing = /^.*? (?:failing: (.*)|is past its (deadline))/.exec(fact);
    if (failing !== null) return { kind: "task failure", signature: shape(failing[1] ?? "past its deadline"), example: fact };
    return undefined;
  }
  if (ordinary.test(text)) return undefined;
  const limb = /^limb (\S+): (.*)$/.exec(text);
  if (limb !== null) return { kind: "error line", unit: `limb ${limb[1]}`, signature: shape(limb[2]), example: text };
  const storage = /^harness-(?:store: |brain: (?=kept no seed |old seeds of its state |its disk has not answered ))(.*)$/.exec(text);
  if (storage !== null) return { kind: "storage", signature: shape(storage[1]), example: text };
  const own = /^harness-brain: (.*)$/.exec(text);
  if (own !== null) return { kind: "error line", unit: "brain", signature: shape(own[1]), example: text };
  const systemd = /^\S+\.service: (.*)$/.exec(text);
  if (systemd !== null) return { kind: "error line", unit: "systemd", signature: shape(systemd[1]), example: text };
  return undefined;
}

// A line with its ids and numbers made `H` and `N`, so lines that differ
// only in those count as one.
export function shape(text) {
  return text.replace(/[0-9a-f]{8,}/g, "H").replace(/\d+/g, "N").slice(0, 200);
}
