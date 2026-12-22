const checks = await Promise.all(["a", "b", "c"].map(async (name) => {
  try {
    await bash({ command: `echo check ${name} >> ran.txt; sleep 4; test ${name} != b || { echo "${name} has no owner"; exit 1; }` });
    return { name, ok: true };
  } catch (e) {
    return { name, ok: false, why: e.output.trim() };
  }
}));
const [helper] = await spawn({ fork: [{ name: "helper", mandate: 'tool bash {"command": "echo helper >> ran.txt; sleep 4"}\nsay The helper is done.' }] });
await bash({ command: "echo last >> ran.txt" });
return { failures: checks.filter((c) => !c.ok), helper: helper.result };
