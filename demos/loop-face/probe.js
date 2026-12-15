// What the open chat's spinner answers a tap with, read in the page by
// moving a mouse over every other pixel around it (the page names the ball
// under a mouse in #panel's data-ball, for its pointer): for each ball, how
// much it takes, and two points on a ray out from its middle through no
// other ball: `in`, 3 px inside the last that is the ball's (its edge, as
// the ball wobbles a px), and `out`, 4 px past that last,
// which is nobody's. It lays what it found over the page, for a
// screenshot. Also whether the old action row or a Done is anywhere.
// An expression for `drive.mjs page … eval`.
(() => {
  const panel = document.querySelector("#panel"), dock = document.querySelector(".pane > .dock");
  const hit = (x, y) => {
    panel.dispatchEvent(new PointerEvent("pointermove", { clientX: x, clientY: y, pointerType: "mouse", bubbles: true }));
    return panel.dataset.ball ?? null;
  };
  const balls = {}, d = dock.getBoundingClientRect(), cells = [];
  for (let y = Math.round(d.top) - 30; y < d.bottom + 30; y += 2) for (let x = Math.round(d.left) - 40; x < d.right + 30; x += 2) {
    const b = hit(x, y);
    if (b === null) continue;
    cells.push([x, y, b]);
    const s = balls[b] ??= { n: 0, sx: 0, sy: 0, x0: x, x1: x, y0: y, y1: y };
    s.n++; s.sx += x; s.sy += y;
    s.x0 = Math.min(s.x0, x); s.x1 = Math.max(s.x1, x); s.y0 = Math.min(s.y0, y); s.y1 = Math.max(s.y1, y);
  }
  const out = {};
  for (const [b, s] of Object.entries(balls)) {
    const cx = s.sx / s.n, cy = s.sy / s.n, r = { across: Math.round(2 * Math.sqrt(4 * s.n / Math.PI)), box: [s.x1 - s.x0 + 2, s.y1 - s.y0 + 2] };
    for (let a = 0; a < 360 && !r.in; a += 15) {
      const ux = Math.cos(a * Math.PI / 180), uy = Math.sin(a * Math.PI / 180);
      let t = 0;
      while (hit(cx + ux * (t + 1), cy + uy * (t + 1)) === b) t++;
      const next = hit(cx + ux * (t + 1), cy + uy * (t + 1)), far = hit(cx + ux * (t + 5), cy + uy * (t + 5));
      if (next === null && far === null) { r.in = [cx + ux * (t - 3), cy + uy * (t - 3)].map(Math.round); r.out = [cx + ux * (t + 5), cy + uy * (t + 5)].map(Math.round); }
    }
    out[b] = r;
  }
  delete panel.dataset.ball;
  {
    const COL = { stop: "#d62728", interrupt: "#ff7f0e", max: "#2ca02c", centre: "#9467bd", model: "#8c564b", tools: "#17becf" };
    const c = document.createElement("canvas");
    c.width = innerWidth; c.height = innerHeight;
    c.style.cssText = "position: fixed; inset: 0; z-index: 99; pointer-events: none; opacity: .45";
    const g = c.getContext("2d");
    for (const [x, y, b] of cells) { g.fillStyle = COL[b]; g.fillRect(x - 1, y - 1, 2, 2); }
    for (const r of Object.values(out)) if (r.in) { g.fillStyle = "#000"; g.fillRect(r.in[0] - 1, r.in[1] - 1, 3, 3); g.fillRect(r.out[0] - 1, r.out[1] - 1, 3, 3); }
    c.id = "probe";
    document.body.append(c);
  }
  const row = document.querySelector(".pane > .acts") !== null;
  const done = [...document.querySelectorAll("button")].some((b) => [b.textContent.trim(), b.getAttribute("aria-label")].includes("Done"));
  return JSON.stringify({ balls: out, row, done });
})()
