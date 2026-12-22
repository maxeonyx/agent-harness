// What the browser limb knows of a page, in a JavaScript world of its own
// beside the page's: it sees the same document, and the page can't see or
// change it. It lasts as long as the document, and so do its refs.
globalThis.harness ??= (() => {
  const CONTROL = "a[href],button,input,select,textarea,summary,label,[contenteditable=''],[contenteditable=true],[role=button],[role=link],[role=checkbox],[role=radio],[role=switch],[role=tab],[role=menuitem],[role=menuitemcheckbox],[role=menuitemradio],[role=option],[role=combobox],[role=textbox],[role=searchbox],[role=treeitem],[role=slider],[role=spinbutton],[onclick],[tabindex]:not([tabindex='-1'])";
  const FIELD = "input,select,textarea,[contenteditable=''],[contenteditable=true],[role=textbox],[role=searchbox],[role=combobox]";
  // What a control is in, for saying which of many it is.
  const HOLDER = "dialog,[role=dialog],[role=alertdialog],[role=menu],[role=listbox],tr,[role=row],li,[role=listitem],[role=option],[role=treeitem],article,[role=article],fieldset,form,section,nav,aside,main";

  const squash = (s, most = Infinity) => {
    const one = (s ?? "").replace(/\s+/g, " ").trim();
    return one.length > most ? one.slice(0, most - 1) + "…" : one;
  };
  const quote = (s) => JSON.stringify(s);
  // Up from a node, out of shadow roots and same-origin frames.
  const parent = (el) => el.parentElement ?? el.getRootNode().host ?? el.ownerDocument.defaultView?.frameElement ?? null;
  const closest = (el, selector) => {
    for (let at = el; at; at = parent(at)) if (at.matches(selector)) return at;
    return null;
  };
  const inside = (el, holder) => {
    for (let at = el; at; at = parent(at)) if (at === holder) return true;
    return false;
  };
  const inner = (frame) => {
    try { return frame.contentDocument?.body ?? null; } catch { return null; }
  };

  const visible = (el) => {
    if (el.checkVisibility && !el.checkVisibility({ visibilityProperty: true, opacityProperty: false })) return false;
    const r = el.getBoundingClientRect();
    return r.width > 0 && r.height > 0;
  };
  // An element's box in the top viewport.
  const box = (el) => {
    const r = el.getBoundingClientRect();
    let { x, y } = r;
    for (let f = el.ownerDocument.defaultView?.frameElement; f; f = f.ownerDocument.defaultView?.frameElement) {
      const o = f.getBoundingClientRect();
      x += o.x + f.clientLeft;
      y += o.y + f.clientTop;
    }
    return { x, y, width: r.width, height: r.height };
  };
  // The deepest element at a point of the top viewport.
  const at = (x, y) => {
    let root = document, found = null;
    for (;;) {
      const top = root.elementFromPoint(x, y);
      if (!top || top === found) return found;
      found = top;
      if (top.shadowRoot) { root = top.shadowRoot; continue; }
      const within = top.matches("iframe,frame") && inner(top);
      if (!within) return found;
      const o = top.getBoundingClientRect();
      x -= o.x + top.clientLeft;
      y -= o.y + top.clientTop;
      root = top.contentDocument;
    }
  };

  const role = (el) => {
    const tag = el.tagName.toLowerCase();
    if (el.getAttribute("role")) return el.getAttribute("role").split(" ")[0];
    if (tag === "a") return "link";
    if (tag === "input") return { checkbox: "checkbox", radio: "radio", submit: "button", button: "button", reset: "button", image: "button", file: "file input", range: "slider" }[el.type] ?? (el.type === "text" ? "textbox" : el.type + " field");
    return { textarea: "textbox", summary: "button", select: "select" }[tag] ?? (el.isContentEditable ? "textbox" : tag);
  };
  const named = (el, ids) => ids.split(/\s+/).map((id) => el.getRootNode().getElementById?.(id)?.textContent).filter(Boolean).join(" ");
  const label = (el) => squash(
    (el.getAttribute("aria-labelledby") && named(el, el.getAttribute("aria-labelledby")))
    || el.getAttribute("aria-label")
    || (el.labels?.length && [...el.labels].map((l) => l.innerText).join(" "))
    || (el.matches("input[type=submit],input[type=button],input[type=reset]") && el.value)
    || (!el.matches("input,select,textarea") && el.innerText)
    || el.getAttribute("alt") || el.querySelector?.("img[alt]")?.alt || el.querySelector?.("svg title")?.textContent
    || el.getAttribute("title") || el.getAttribute("placeholder") || el.getAttribute("name") || "", 80);
  const value = (el) => {
    if (el.matches("input[type=password]")) return el.value ? "(set)" : "";
    if (el.matches("input[type=checkbox],input[type=radio]")) return null;
    if (el.matches("select")) return [...el.selectedOptions].map((o) => o.label).join(", ");
    if (el.matches("input,textarea")) return el.value;
    return el.isContentEditable ? el.innerText : null;
  };
  const state = (el) => {
    const said = [];
    if (el.checked || el.getAttribute("aria-checked") === "true") said.push("checked");
    if (el.getAttribute("aria-selected") === "true" || (el.getAttribute("aria-current") ?? "false") !== "false") said.push("current");
    if (el.getAttribute("aria-expanded") === "true") said.push("open");
    if (disabled(el)) said.push("disabled");
    return said;
  };
  const disabled = (el) => el.disabled || el.getAttribute("aria-disabled") === "true";
  const is = (el) => {
    const frame = el.matches("iframe,frame");
    const name = frame ? el.title || el.src.split("/")[2] || "" : label(el);
    return role(el) + (name ? " " + quote(name) : "");
  };
  // A row's text without every option of the selects in it.
  const reads = (el) => [...el.querySelectorAll("select")].reduce((text, s) => text.replace(s.innerText, " "), el.innerText ?? "");
  // The thing it is in that tells it from others like it: what opened its
  // menu, or the nearest holder that says more than it does.
  const where = (el) => {
    const own = label(el);
    for (let at = parent(el); at; at = parent(at)) {
      if (!at.matches(HOLDER)) continue;
      if (at.matches("[role=menu],[role=listbox]")) {
        const said = (at.getAttribute("aria-labelledby") ?? "").split(/\s+/).map((id) => at.getRootNode().getElementById?.(id)).find((o) => o && !inside(o, at) && closest(o, CONTROL) === o);
        const owners = at.id ? [...at.getRootNode().querySelectorAll("[aria-controls],[aria-owns]")].filter((o) => !inside(o, at) && [o.getAttribute("aria-controls"), o.getAttribute("aria-owns")].includes(at.id)) : [];
        // Many rows may share one menu: only the open one is its opener.
        const opener = said ?? (owners.length === 1 ? owners[0] : owners.filter((o) => o.getAttribute("aria-expanded") === "true")[0]);
        if (opener) return `the menu of ${is(opener)}${opener === el ? "" : from(where(opener))}`;
      }
      const text = squash(reads(at), at.matches("dialog,[role=dialog],[role=alertdialog]") ? 300 : 120);
      if (text && text !== own) return `${at.getAttribute("role") ?? { tr: "row", li: "item" }[at.localName] ?? at.localName} ${quote(text)}`;
    }
    return null;
  };
  const from = (place) => (place ? `, in ${place}` : "");
  const says = (el) => is(el) + from(where(el));

  // Refs: `@7` is that very element, for as long as the document has it.
  const numbered = new Map();
  const numbers = new WeakMap();
  const ref = (el) => {
    if (!numbers.has(el)) {
      numbers.set(el, numbered.size + 1);
      numbered.set(numbered.size + 1, el);
    }
    return "@" + numbers.get(el);
  };
  const all = (selector) => {
    const n = /^@(\d+)$/.exec(selector)?.[1];
    if (!n) return [...document.querySelectorAll(selector)];
    const el = numbered.get(Number(n));
    if (!el) throw new Error(`no ${selector}: it is of a page that has gone, so look again`);
    if (!el.isConnected) throw new Error(`${selector} (${is(el)}) is gone from the page: look again`);
    return [el];
  };
  // The one element to act on.
  const one = (selector) => {
    const found = all(selector);
    if (!found.length) throw new Error("no element matches " + selector);
    const seen = found.filter(visible);
    if (!seen.length) throw new Error(`${selector} is not visible`);
    if (seen.length > 1) {
      const shown = seen.slice(0, 10).map((el) => `\n  ${ref(el)} ${says(el)}`).join("");
      throw new Error(`${selector} matches ${seen.length} visible elements, so nothing was done. Give the ref of the one you mean:${shown}${seen.length > 10 ? "\n  …" : ""}`);
    }
    return seen[0];
  };

  // Every document and shadow root that can be reached.
  const roots = (root) => [root, ...[...root.querySelectorAll("*")].flatMap((el) => {
    const within = el.shadowRoot ?? (el.matches("iframe,frame") ? inner(el)?.ownerDocument : null);
    return within ? roots(within) : [];
  })];
  const controls = () => roots(document).flatMap((r) => [...r.querySelectorAll(CONTROL)]).filter((el) => !el.matches("label") && visible(el));
  // Every line that shows.
  const lines = () => roots(document).flatMap((r) => [...(r.documentElement ?? r).children])
    .flatMap((el) => (el.innerText ?? "").split("\n")).map((l) => squash(l)).filter(Boolean);
  // A control as `look` shows it, with its ref.
  const control = (el) => {
    const held = value(el), about = state(el);
    const to = el.matches("a[href]") ? " → " + squash(el.href.startsWith(location.origin) ? el.href.slice(location.origin.length) : el.href, 80) : "";
    return `[${ref(el)} ${is(el)}${held === null ? "" : " = " + quote(squash(held, 80))}${about.length ? " (" + about.join(", ") + ")" : ""}${to}]`;
  };
  // What a click leaves a control that is on or off, or open or shut.
  const toggled = (el) => {
    const on = el.matches("input[type=checkbox],input[type=radio]") ? el.checked : { true: true, false: false }[el.getAttribute("aria-checked")];
    if (on !== undefined) return on ? "now checked" : "now not checked";
    return { true: "now open", false: "now shut" }[el.getAttribute("aria-expanded")] ?? null;
  };

  let aim = null, hit = null, before = null;
  return {
    // Where to click `selector`: its centre, scrolled into view.
    aim(selector) {
      aim = one(selector);
      if (disabled(aim)) throw new Error(`${says(aim)} is disabled`);
      aim.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
      const b = box(aim);
      return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
    },
    // What a click at a point lands on, now that the mouse is there. After
    // `aim`, it must be what was aimed at.
    lands(x, y, aimed) {
      const top = at(x, y);
      if (aimed && !(top && (inside(top, aim) || (aim.matches("input") && top.closest("label")?.control === aim)))) {
        const over = top ? says(closest(top, CONTROL) ?? top) : "nothing";
        throw new Error(`${says(aim)} is covered at its centre (${Math.round(x)}, ${Math.round(y)}) by ${over}, so nothing was clicked`);
      }
      const on = top && (closest(top, CONTROL + ",iframe") ?? top);
      hit = on?.matches("label") ? on.control ?? on : on;
      return on ? says(on) : "nothing";
    },
    // Ready a field for typing, or set one that typing can't. Says which.
    field(selector, text) {
      const el = one(selector);
      if (!el.matches(FIELD)) throw new Error(`${says(el)} is not a field`);
      if (disabled(el) || el.readOnly) throw new Error(`${says(el)} can't be changed: it is disabled or read-only`);
      aim = el;
      el.scrollIntoView({ block: "center", behavior: "instant" });
      const tell = () => {
        el.dispatchEvent(new Event("input", { bubbles: true }));
        el.dispatchEvent(new Event("change", { bubbles: true }));
      };
      if (el.matches("select")) {
        const o = [...el.options].find((o) => o.value === text || o.label.trim() === text);
        if (!o) throw new Error(`${says(el)} has no option ${quote(text)}: it has ${[...el.options].slice(0, 40).map((o) => quote(o.label.trim())).join(", ")}`);
        el.value = o.value;
        tell();
        return "set";
      }
      // Typing does not reach these.
      if (el.matches("input") && /^(date|time|datetime-local|month|week|color|range)$/.test(el.type)) {
        el.value = text;
        tell();
        if (el.value !== text) throw new Error(`${says(el)} would not take ${quote(text)}: a ${el.type} wants its own format`);
        return "set";
      }
      if (el.matches("input[type=checkbox],input[type=radio],input[type=file]")) throw new Error(`${says(el)} is not filled: click it`);
      el.focus();
      if (typeof el.select === "function") el.select();
      else el.ownerDocument.execCommand("selectAll");
      return "type";
    },
    // What the field `field` readied holds now.
    held() {
      return `${says(aim)}, now ${quote(squash(value(aim) ?? "", 200))}`;
    },
    // Whether an element is there to see.
    there(selector) {
      try { return all(selector).some(visible); } catch (e) { if (selector.startsWith("@")) return false; throw e; }
    },
    // What has focus, for a key or typing.
    focused() {
      let el = document.activeElement;
      while (el) {
        const next = el.shadowRoot?.activeElement ?? (el.matches("iframe,frame") ? inner(el)?.ownerDocument.activeElement : null);
        if (!next) break;
        el = next;
      }
      return !el || el === document.body ? "the page" : says(el);
    },
    // The page as it reads, its controls in place, each with its ref.
    look(selector, most) {
      const modal = [...document.querySelectorAll("dialog[open],[aria-modal=true]")].filter(visible).pop();
      const root = selector ? one(selector) : modal ?? document.body;
      const lines = [];
      let line = "";
      const end = () => { if (line.trim()) lines.push(squash(line)); line = ""; };
      const walk = (node) => {
        if (node.nodeType === Node.TEXT_NODE) { line += node.data; return; }
        if (node.nodeType !== Node.ELEMENT_NODE || node.matches("script,style,noscript,template,head")) return;
        const style = node.ownerDocument.defaultView.getComputedStyle(node);
        if (style.display === "none") return;
        const contents = style.display === "contents";
        if (!contents && style.visibility !== "visible" && !node.children.length) return;
        const cell = node.matches("td,th,[role=cell],[role=gridcell]");
        const block = !contents && !cell && !/^inline|^none/.test(style.display);
        if (block) end();
        if (node.matches(CONTROL) && !node.matches("label") && visible(node)) {
          line += ` ${control(node)} `;
          // A row or card that is itself a control holds others.
          if (node.querySelector(CONTROL) && !node.matches("select,a,button")) for (const child of node.childNodes) if (child.nodeType === 1) walk(child);
        } else if (node.matches("iframe,frame")) {
          const body = inner(node);
          end();
          if (body && visible(node)) walk(body);
          else if (visible(node)) lines.push(`(a frame ${quote(node.title || node.src.slice(0, 80))}, which only a click at x and y, and typing, reach)`);
        } else {
          if (/^H[1-6]$/.test(node.tagName)) line += "#".repeat(Number(node.tagName[1])) + " ";
          if (node.matches("img[alt]") && node.alt) line += ` (image ${quote(squash(node.alt, 60))}) `;
          for (const child of (node.shadowRoot ?? node).childNodes) child.localName === "slot" ? child.assignedNodes({ flatten: true }).forEach(walk) : walk(child);
        }
        if (cell) line += " | ";
        if (block || node.localName === "br") end();
      };
      walk(root);
      end();
      const text = lines.join("\n");
      const head = `${document.title} — ${location.href}${!selector && modal ? "\n(only the open dialog: look at `body` for all)" : ""}\n`;
      return head + (text.length <= most ? text : `${text.slice(0, most)}\n… cut: ${text.length - most} more characters. look at one element for the part you need.`);
    },
    // How the page differs from when this was last asked, or that it is
    // another document.
    changed() {
      const was = before, now = { url: location.href, title: document.title };
      before = { url: now.url, lines: lines(), controls: new Set(controls()) };
      if (!was) return { ...now, loaded: true };
      const less = (a, b) => {
        const left = new Map();
        for (const l of b) left.set(l, (left.get(l) ?? 0) + 1);
        return a.filter((l) => { const n = left.get(l) ?? 0; left.set(l, n - 1); return n <= 0; });
      };
      const cut = (all) => all.slice(0, 15).map((l) => squash(l, 160)).concat(all.length > 15 ? [`… ${all.length - 15} more lines`] : []);
      const fresh = [...before.controls].filter((el) => !was.controls.has(el));
      const few = fresh.length <= 15, names = new Set(few ? fresh.map(label) : []);
      const on = hit?.isConnected ? toggled(hit) : null;
      hit = null;
      return {
        ...now, state: on, moved: was.url !== now.url,
        gone: cut(less(was.lines, before.lines)),
        came: cut(less(before.lines, was.lines).filter((l) => !names.has(l))),
        controls: few ? fresh.map(control) : [`${fresh.length} of them, so look`],
      };
    },
  };
})();
