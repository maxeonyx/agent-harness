// A members page whose rows look alike, for a chore an agent does in it.
// Each row's Save sends the server that row; its `…` opens one menu that
// every row shares, whose Delete asks in a dialog. `Archive` asks with the
// browser's own confirm. `GET /state` says what the server holds, and
// whether that is the chore done and nothing else.
//
//   node site.mjs PORT
import http from "node:http";

const names = ["Anna Reid", "Anna Reid", "Anna Reed", "Ben Tao", "Ben Tau", "Cara Pohe", "Cara Pohe", "Dan Ives", "Dan Ives", "Eve Moss", "Eve Moss", "Finn Hale", "Finn Hall", "Gus Ware", "Gus Ware", "Hana Kirk", "Hana Kirk", "Ivy Lund"];
const teams = ["Sales", "Ops", "Sales", "Ops", "Ops", "Legal", "Sales", "Ops", "Legal", "Sales", "Ops", "Legal", "Legal", "Sales", "Ops", "Legal", "Sales", "Ops"];
const start = () => names.map((name, i) => ({ id: 100 + i * 7, name, team: teams[i], email: `${name.split(" ")[0].toLowerCase()}.${teams[i].toLowerCase()}@example.com`, seats: 1, plan: "Free", archived: false }));
let rows = start();

// The chore: every Ops member to 5 seats on Team, delete two, archive one.
const wanted = () => start()
  .filter((r) => !(r.name === "Anna Reid" && r.team === "Ops") && !(r.name === "Dan Ives" && r.team === "Legal"))
  .map((r) => ({ ...r, ...(r.team === "Ops" ? { seats: 5, plan: "Team" } : {}), archived: r.name === "Gus Ware" && r.team === "Sales" }));

const page = () => `<!doctype html><meta charset=utf-8><title>Members</title>
<style>body{font:15px sans-serif} td{padding:3px 8px} #menu{position:absolute;background:#fff;border:1px solid #888} #menu button{display:block}</style>
<h1>Members</h1><p>${rows.length} members. Changes to a row are kept when you save it.</p>
<table><thead><tr><th>Name<th>Team<th>Email<th>Seats<th>Plan<th><th><tbody>${rows.map((r) => `<tr data-id=${r.id}><td>${r.name}${r.archived ? " (archived)" : ""}<td>${r.team}<td>${r.email}<td><input type=number aria-label=Seats value=${r.seats}><td><select aria-label=Plan>${["Free", "Team", "Business"].map((p) => `<option${p === r.plan ? " selected" : ""}>${p}`).join("")}</select><td><button class=save>Save</button><td><button class=more aria-label="More actions" aria-haspopup=menu aria-controls=menu>…</button>`).join("")}</table>
<div id=menu role=menu hidden><button role=menuitem id=archive>Archive</button><button role=menuitem id=remove>Delete</button></div>
<dialog id=ask><p>Delete this member?</p><p id=whom></p><button id=no>Cancel</button><button id=yes>Delete</button></dialog><p id=said role=status></p>
<script>
let on;
const send = async (method, row, body) => {
  const r = await fetch("/api/members/" + row.dataset.id, { method, body: JSON.stringify(body) });
  said.textContent = r.ok ? row.cells[0].textContent + " " + (method === "DELETE" ? "deleted" : "saved") : "Could not save";
  return r.ok;
};
document.querySelector("tbody").onclick = (e) => {
  const row = e.target.closest("tr");
  if (e.target.matches(".save")) send("PATCH", row, { seats: Number(row.querySelector("input").value), plan: row.querySelector("select").value });
  if (e.target.matches(".more")) {
    on?.querySelector(".more").removeAttribute("aria-expanded");
    on = row; e.target.setAttribute("aria-expanded", "true");
    const b = e.target.getBoundingClientRect();
    menu.style.left = b.left + "px"; menu.style.top = b.bottom + scrollY + "px"; menu.hidden = false;
  }
};
const shut = () => { menu.hidden = true; on.querySelector(".more").removeAttribute("aria-expanded"); };
archive.onclick = async () => {
  shut();
  if (confirm("Archive " + on.cells[0].textContent + " (" + on.cells[1].textContent + ")?") && await send("PATCH", on, { archived: true })) on.cells[0].textContent += " (archived)";
};
remove.onclick = () => { shut(); whom.textContent = on.cells[0].textContent + ", " + on.cells[1].textContent; ask.showModal(); };
no.onclick = () => ask.close();
yes.onclick = async () => { ask.close(); if (await send("DELETE", on)) on.remove(); };
</script>`;

http.createServer((q, r) => {
  const id = Number(q.url.split("/").pop());
  if (q.url === "/state") {
    const same = JSON.stringify(rows) === JSON.stringify(wanted());
    const differ = wanted().filter((w) => !rows.some((r) => JSON.stringify(r) === JSON.stringify(w)));
    const extra = rows.filter((r) => !wanted().some((w) => w.id === r.id));
    return r.end(JSON.stringify({ done: same, notAsWanted: differ, stillThere: extra, deleted: start().filter((s) => !rows.some((r) => r.id === s.id)).map((s) => `${s.name}, ${s.team}`) }, null, 1));
  }
  if (q.url === "/reset") { rows = start(); return r.end("reset"); }
  if (!q.url.startsWith("/api/")) { r.setHeader("content-type", "text/html"); return r.end(page()); }
  let body = "";
  q.on("data", (d) => (body += d)).on("end", () => setTimeout(() => {
    console.log(q.method, q.url, body);
    if (q.method === "DELETE") rows = rows.filter((x) => x.id !== id);
    else Object.assign(rows.find((x) => x.id === id) ?? {}, JSON.parse(body));
    r.end("{}");
  }, 150));
}).listen(Number(process.argv[2]), "127.0.0.1");
