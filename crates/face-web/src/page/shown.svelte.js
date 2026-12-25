// What the page's rows show, for its Svelte components to read: raw state
// (never proxied), set by the page's drawing each time it draws. Setting a
// value equal to the last (`===`) wakes nothing, and a row's object is
// replaced only when its value is (map.js), so a component updates only
// where a row it reads changed.
class Shown {
  // The usage row (`view.usage`) and the brain's limb (`view.brain`).
  usage = $state.raw(null);
  brain = $state.raw(null);
  // What holds every ready task at the clock (`holdOf`, map.js), as its kind
  // and the instant it lifts, so an unchanged hold is an unchanged value.
  holdKind = $state.raw(null);
  holdUntil = $state.raw(null);
  // Whether the provider refuses the login, by the last answer an agent had
  // (a 401), which signing in again may mend.
  refused = $state.raw(false);
  // The build the brain runs, the limbs still on the build before, what a
  // limb cannot do on its machine, often for want of Max (the harness row's
  // `source`, `superseded`, `faults`), and
  // the build this tab waits on while one checks its gate (`can.checking`).
  source = $state.raw(null);
  superseded = $state.raw(null);
  faults = $state.raw(null);
  checking = $state.raw(null);
  // The open card's task and the task it belongs to (`drawPanel`, card.js).
  open = $state.raw(null);
  openParent = $state.raw(null);
}
export const shown = new Shown();
