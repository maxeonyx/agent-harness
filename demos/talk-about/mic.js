// A dictation the demo feeds, in place of the page's own: once the microphone
// is on, `hear(text)` is the transcript so far, sent as the harness sends it.
{
  const Real = WebSocket;
  let ws = null, heard = "";
  class Fed extends EventTarget {
    readyState = 0; bufferedAmount = 0;
    constructor() {
      super();
      ws = this; heard = "";
      setTimeout(() => { this.readyState = 1; this.onopen?.(); this.say({ listening: true }); }, 50);
    }
    say(m) { this.onmessage?.({ data: JSON.stringify(m) }); }
    send(m) { if (typeof m === "string" && m.includes("stop")) setTimeout(() => this.say({ final: true, whole: true }), 300); }
    close() { this.readyState = 3; }
  }
  globalThis.WebSocket = new Proxy(Real, { construct: (R, [url, ...a]) => String(url).includes("/dictation") ? new Fed() : new R(url, ...a) });
  // Word by word, as the face's own (dictation.rs), though what changed is one edit.
  const words = (text) => text.match(/\s*\S+/g) ?? [], long = (list) => list.join("").length;
  globalThis.hear = (text) => {
    const a = words(heard), b = words(text);
    let start = 0, end = 0;
    while (start < a.length && a[start] === b[start]) start++;
    while (end < a.length - start && end < b.length - start && a.at(-1 - end) === b.at(-1 - end)) end++;
    ws.say({ edits: [{ at: long(a.slice(0, start)), cut: long(a.slice(start, a.length - end)), put: b.slice(start, b.length - end).join("") }] });
    heard = text;
    return text;
  };
}
