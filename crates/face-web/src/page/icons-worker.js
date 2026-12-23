// ─── A worker that works out the blobs' icons as the page loads ───────────
// Each icon's distances (icons.js), told once by its path; then it ends.
import { ICON, iconField, ROLE } from "./icons.js";

for (const ic of new Set([...Object.values(ICON), ...Object.values(ROLE)])) {
  const field = iconField(ic);
  postMessage({ path: ic.path, field }, [field.buffer]);
}
close();
