// `Date` with nothing in it that varies: no now, and everywhere is UTC.
(() => {
  const Host = Date;
  const at = Host.prototype;
  const now = () => {
    throw new TypeError("there is no clock here: give Date a time, such as one a command printed");
  };
  for (const part of ["Day", "Date", "FullYear", "Hours", "Milliseconds", "Minutes", "Month", "Seconds"]) {
    at["get" + part] = at["getUTC" + part];
    if (part !== "Day") at["set" + part] = at["setUTC" + part];
  }
  delete at.getYear;
  delete at.setYear;
  at.getTimezoneOffset = () => 0;
  at.toString = at.toLocaleString = at.toUTCString;
  at.toDateString = at.toLocaleDateString = function () { return this.toISOString().slice(0, 10); };
  at.toTimeString = at.toLocaleTimeString = function () { return this.toISOString().slice(11, 19); };
  // The engine reads a time that names no zone as the machine's own.
  const zoned = (text) =>
    /^\s*\d{4}(-\d\d(-\d\d)?)?\s*$|(Z|GMT|UTC|[+-]\d\d:?\d\d)(\s*\(.*\))?\s*$/i.test(text)
      ? text
      : /^\s*\d{4}-\d\d-\d\dT/.test(text) ? text.trim() + "Z" : text + " UTC";
  const parse = (text) => Host.parse(zoned(String(text)));
  function Clockless(...given) {
    if (!new.target || given.length === 0) now();
    if (given.length > 1) return new Host(Host.UTC(...given));
    const one = given[0] instanceof Host ? given[0].getTime() : given[0];
    return new Host(typeof one === "string" ? parse(one) : one);
  }
  Clockless.prototype = at;
  Clockless.UTC = Host.UTC;
  Clockless.parse = parse;
  Clockless.now = now;
  at.constructor = Clockless;
  Object.defineProperty(Clockless, "name", { value: "Date" });
  globalThis.Date = Clockless;
  delete Math.random;
  delete globalThis.performance;
})();
