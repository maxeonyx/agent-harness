// `keep` and `kept`, for a program that has the calls of those names. Each
// value is saved as the JavaScript that makes it, so it comes back as it went
// in, or `keep` throws, naming the part that can't be saved. `make` runs such
// a text, `bytes` measures one, and `loads` says why a later program could
// not load them all, if it couldn't.
//
// A program that waits while the harness restarts on a new build is run again
// with that build's copy of this. It may write a value differently, since what
// counts is what the record has. But a `keep` that it lets through where this
// refused, or the other way round, ends that program.
((make, bytes, loads) => {
  const { keep, kept } = globalThis;
  if (!keep) return;
  const MIB = 1 << 20;
  // How much one `keep` saves: everyday, and at most.
  const EVERYDAY = 4 * MIB;
  const MOST = 8 * MIB;
  // How deep a value may nest: the engine's stack has room for nearly twice this.
  const DEEP = 100;

  const sized = (n) => n < 1024 ? `${n} B` : n < MIB ? `${Math.ceil(n / 1024)} KiB` : `${(n / MIB).toFixed(2)} MiB`;
  const failed = (why) => `\`keep\` saved nothing: ${why}`;
  const text = (f) => Function.prototype.toString.call(f);
  const plain = (value) => value === null || !["object", "function", "symbol"].includes(typeof value);

  // A function's text as an expression with its name: a function or an arrow,
  // or a method, whose text means nothing outside an object.
  const written = (f, refuse) => {
    const source = text(f), name = JSON.stringify(String(f.name));
    if (/\{\s*\[native code\]\s*\}\s*$/.test(source)) refuse("is built in, so it has no source");
    if (/^class\b/.test(source)) refuse("is a class");
    for (const form of [`({[${name}]:${source}\n})[${name}]`, `({${source}\n})[${name}]`]) {
      let made;
      try { made = make(form, "keep", {}); } catch { continue; }
      if (typeof made !== "function" || text(made) !== source || made.name !== f.name) continue;
      const own = Reflect.ownKeys(f).find((key) => !Object.hasOwn(made, key));
      if (own !== undefined) refuse(`is a function with a field of its own, ${String(own)}`);
      return form;
    }
    refuse("is a function its source doesn't make again");
  };

  // The text that makes `value`. It is walked twice: to check it and find
  // what is in it at more than one place, which then comes back as one thing
  // in each, and to write it.
  const source = (name, value) => {
    let out = "", writing = false, count = 0;
    const path = [name], seen = new Set(), open = new Set(), shared = new Map();
    const refuse = (why) => { throw new TypeError(failed(`\`${path.join("")}\` ${why}.`)); };
    const say = (text) => { if (writing) out += text; };
    const inside = (before, key, after, value) => {
      if (plain(value)) { write(value); return; }
      path.push(before + key + after);
      write(value);
      path.pop();
    };
    const field = (object, key) => {
      if (writing) return object[key];
      const is = Object.getOwnPropertyDescriptor(object, key);
      if (!("value" in is && is.enumerable && is.writable && is.configurable)) refuse(`has a field that isn't a plain one, ${String(key)}`);
      return is.value;
    };
    const only = (object, allowed) => {
      const own = writing ? undefined : Reflect.ownKeys(object).find((key) => !allowed(key));
      if (own !== undefined) refuse(`has a field of its own, ${String(own)}`);
    };
    const write = (value) => {
      if (plain(value)) {
        if (typeof value === "string") say(JSON.stringify(value));
        else if (typeof value === "bigint") say(`${value}n`);
        else say(Object.is(value, -0) ? "-0" : String(value));
      } else if (typeof value === "symbol") {
        refuse("is a symbol");
      } else if (!writing) {
        if (open.has(value)) refuse("contains itself");
        if (seen.has(value)) { shared.set(value, undefined); return; }
        if (path.length > DEEP) { path.length = 1; refuse(`is nested more than ${DEEP} deep`); }
        seen.add(value);
        open.add(value);
        object(value);
        open.delete(value);
      } else if (!shared.has(value)) {
        object(value);
      } else if (shared.get(value) !== undefined) {
        say(`$kept[${shared.get(value)}]`);
      } else {
        const n = count++;
        say(`($kept[${n}]=`);
        object(value);
        say(")");
        shared.set(value, n);
      }
    };
    const object = (value) => {
      if (!Object.isExtensible(value)) refuse("is frozen or sealed");
      if (typeof value === "function") { say(written(value, refuse)); return; }
      const kind = Object.getPrototypeOf(value);
      let i = 0;
      if (kind === Array.prototype && Array.isArray(value)) {
        let there = 1;
        say("[");
        for (; i < value.length; i++) {
          if (Object.hasOwn(value, i)) {
            there++;
            inside("[", i, "]", field(value, i));
          }
          say(",");
        }
        say("]");
        // Its items and its length: looking at each key takes far longer.
        if (!writing && Reflect.ownKeys(value).length !== there) {
          only(value, (key) => key === "length" || (typeof key === "string" && /^\d+$/.test(key)));
        }
      } else if (kind === Object.prototype || kind === null) {
        only(value, (key) => typeof key === "string");
        say(kind ? "({" : '({"__proto__":null,');
        for (const key of Object.getOwnPropertyNames(value)) {
          const name = JSON.stringify(key);
          say(key === "__proto__" ? `[${name}]:` : `${name}:`);
          const word = /^[\w$]+$/.test(key);
          inside(word ? "." : "[", word ? key : name, word ? "" : "]", field(value, key));
          say(",");
        }
        say("})");
      } else if (kind === Map.prototype) {
        only(value, () => false);
        say("new Map([");
        for (const [key, one] of value) {
          say("[");
          inside("'s key ", i, "", key);
          say(",");
          inside("'s value ", i++, "", one);
          say("],");
        }
        say("])");
      } else if (kind === Set.prototype) {
        only(value, () => false);
        say("new Set([");
        for (const one of value) {
          inside("'s item ", i++, "", one);
          say(",");
        }
        say("])");
      } else if (kind === Date.prototype) {
        only(value, () => false);
        say(`new Date(${value.getTime()})`);
      } else if (kind === RegExp.prototype) {
        only(value, (key) => key === "lastIndex");
        say(`Object.assign(new RegExp(${JSON.stringify(value.source)},"${value.flags}"),{lastIndex:${value.lastIndex}})`);
      } else if (kind === Promise.prototype) {
        refuse("is a promise: `await` it first");
      } else {
        refuse(`is of the class ${value.constructor?.name || "(none)"}: only plain data, Map, Set, Date, RegExp and functions can be kept`);
      }
    };
    write(value);
    seen.clear();
    writing = true;
    write(value);
    return count ? `(($kept)=>${out})([])` : out;
  };

  const save = (values, more) => {
    const kind = plain(values) || typeof values !== "object" ? undefined : Object.getPrototypeOf(values);
    if (kind === Promise.prototype) throw new TypeError(failed("it was given a promise: `await` it first."));
    if (kind !== Object.prototype && kind !== null) {
      throw new TypeError(failed("it takes one plain object, each value under its name, as `await keep({ answers })` gives it."));
    }
    const sources = {}, sizes = [];
    let total = 0;
    for (const name of Reflect.ownKeys(values)) {
      // `await` takes an object with a `then` for a promise.
      if (typeof name === "symbol" || name === "then" || name === "__proto__") {
        throw new TypeError(failed(`\`${String(name)}\` has a meaning of its own in JavaScript: give that value another name.`));
      }
      sources[name] = source(name, values[name]);
      const size = bytes(sources[name]);
      total += size;
      sizes.push([size, name]);
    }
    const most = more ? MOST : EVERYDAY;
    if (total > most) {
      sizes.sort(([a], [b]) => b - a);
      const largest = sizes.slice(0, 10).map(([size, name]) => `${name} (${sized(size)})`).join(", ");
      throw new RangeError(failed(`that is ${total} bytes, and it holds ${most} (${sized(most)}). Largest first: ${largest}. ${
        more ? "That is the most there is: keep less of it, or put it in a file." :
        `Keep less of it, such as what you worked out from it. If your task really needs all of it, \`keep({ … }, { more: true })\` holds ${sized(MOST)}: not recommended, since every program that calls \`kept\` loads it all.`
      }`));
    }
    const why = loads(sources);
    if (why) throw new RangeError(failed(`a later program could not load it (${why}). Keep less of it, or put it in a file.`));
    return sources;
  };

  globalThis.keep = async (values, { more = false } = {}) => {
    let sources;
    try {
      sources = save(values, more);
    } catch (e) {
      // The engine throws either when its memory is full.
      if (!e || e.message === "out of memory") throw new RangeError(failed("this program is out of memory. Keep less of it."));
      // From here, so its first lines say where the program called this.
      throw new e.constructor(e.message);
    }
    await keep(sources);
  };

  globalThis.kept = async () => {
    const values = await kept();
    const names = Object.keys(values);
    // What their functions see by name: each other, once all are made.
    const scope = Object.create(null);
    for (const name of names) values[name] = make(values[name], name, scope);
    Object.freeze(Object.assign(scope, values));
    return new Proxy(values, {
      get: (all, name) => {
        if (name in all || typeof name === "symbol" || name === "then" || name === "toJSON") return all[name];
        throw new ReferenceError(`\`${name}\` isn't kept. ${names.length ? `Kept: ${names.join(", ")}.` : "Nothing is, in this context."}`);
      },
    });
  };
})
