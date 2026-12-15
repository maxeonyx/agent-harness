// The wheel streams of demos/page-reflick/run.sh, as `drive page` steps:
// each event a CDP mouseWheel at its time. A stream is a list
// of [ms to the next event, deltaY].
const [name] = process.argv.slice(2);
let seed = 3;
const rnd = () => ((seed = (seed * 16807) % 2147483647) / 2147483647);
// A free-spinning wheel's coast: one notch (deltaY -100) an event, the
// intervals growing from `from` to `to` ms over n events.
const coast = (n, from, to) => Array.from({ length: n }, (_, i) => [from * (to / from) ** (i / (n - 1)), -100]);
// The same coast as a USB wheel reports it: each notch at its moment,
// rounded up to the receiver's 8 ms polls, notches that share a poll sent
// as one event, with a millisecond of jitter.
function polled(stream) {
  let t = 0, at = [];
  for (const [ms] of stream) { at.push(Math.ceil(t / 8) * 8 + rnd()); t += ms; }
  const out = [];
  for (let i = 0; i < at.length; i++) {
    if (out.length && Math.abs(at[i] - out.at(-1).t) < 2) out.at(-1).dy -= 100;
    else out.push({ t: at[i], dy: -100 });
  }
  return out.map((e, i) => [i + 1 < out.length ? out[i + 1].t - e.t : 0, e.dy]);
}
const streams = {
  // coasting, then flicked again while it still coasts
  reflick: () => [...coast(30, 8, 80), ...coast(12, 8, 12), ...coast(10, 12, 60)],
  // one long coast, as polled
  coast: () => polled(coast(60, 8, 120)),
  // a trackpad's momentum: 16 ms frames, a speed of 5 px/ms decaying over 400 ms
  momentum: () => Array.from({ length: 120 }, (_, i) => [16, -Math.round(5 * Math.exp(-i * 16 / 400) * 16)]).filter(([, dy]) => dy),
};
// A CDP round trip takes a frame, so each event carries its own time,
// which the page reads as its timeStamp. They start 10 s on, ahead of the
// page run reaching the stream: events whose times had passed all came to
// the page with one timeStamp.
let t = Date.now() / 1000 + 10;
for (const [ms, dy] of streams[name]()) {
  console.log("cdp");
  console.log("Input.dispatchMouseEvent");
  console.log(JSON.stringify({ type: "mouseWheel", x: 640, y: 450, deltaX: 0, deltaY: dy, timestamp: t }));
  t += ms / 1000;
}
