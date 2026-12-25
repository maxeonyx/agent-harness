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
  at.toString = at.toUTCString;
  at.toDateString = function () { return this.toISOString().slice(0, 10); };
  at.toTimeString = function () { return this.toISOString().slice(11, 19); };
  for (const part of ["", "Date", "Time"]) {
    const said = at[`to${part}String`];
    at[`toLocale${part}String`] = function (_, how) {
      if (!/^(UTC|GMT)?$/i.test(how?.timeZone ?? "")) {
        throw new RangeError(`only UTC is known here, not ${how.timeZone}: have a command print the time`);
      }
      return said.call(this);
    };
  }
  // The engine reads a time that names no zone as the machine's own, and one
  // that names a zone it doesn't know as if it named none.
  const parse = (given) => {
    const text = String(given).trim().replace(/\s*\([^)]*\)$/, "");
    if (/^\d{4}(-\d\d(-\d\d)?)?$/.test(text)) return Host.parse(text);
    const zone = /(Z|GMT|UTC|:\d\d(\.\d+)?(\s+\d{4})?\s*(GMT|UTC)?[+-]\d\d:?\d\d)$/i;
    const words = text.replace(zone, "").match(/[a-z]+/gi) ?? [];
    const known = /^(T|[AP]M|(mon|tue|wed|thu|fri|sat|sun|jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*)$/i;
    if (!words.every((word) => known.test(word))) return NaN;
    if (zone.test(text)) return Host.parse(text);
    if (/(\s|:\d\d(\.\d+)?)[+-]\d\d?(:?\d\d)?$/.test(text)) return NaN; // an offset the engine would drop
    return Host.parse(/^\d{4}-\d\d-\d\dT/.test(text) ? text + "Z" : text + " UTC");
  };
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
