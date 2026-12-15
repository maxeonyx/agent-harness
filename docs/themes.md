# Making a theme

You make the next theme, or take one further. A theme is one area's art: every agent in the area gets its own painting of it, behind its whole chat window. There are more areas than themes, and Max wants "to be able to spin up additional themes at will", each as good as the set he called "Absolute beast. I love it."

The contract is the top comment of `crates/face-web/src/page/theme.js`, the concept is `Theme` in `crates/core/src/design.rs`, and the bars are in `dev/theme-check.mjs`. The set is every `theme-*.js`: each opens with what it depicts, who each agent is, its technique, and what was tried and dropped and why. Read them all, and look at the whole set side by side before choosing a direction.

## What a theme must be

A picture worth hanging, not a decoration or a stock effect: depth, light, material, composition, a restrained palette, made with real generative technique. Max asked for art that is "really elegant and artistic", and of a round that fell short: "They're like 10% better, where I wanted like 5 times better." Calm where text sits: the painting holds still behind the chat window while the chat scrolls over it, so its drama can't come from deep darks where text runs, and its subject belongs where text doesn't. Distinct from every theme in the set in what it looks at and how it's made, not only colour, so it reads as itself at thumbnail size (of the first set: "Harbor and Cowrie seem very similar right now"). Agents in one area told apart at a glance by colour as well as composition: of Pāua, "it needs inner variation in colour and identity, not just layout, so that individual agents within an area are distinguishable at a glance."

Tried and not taken, so start somewhere else:

- Riso, a risograph print: "Maybe I don't really like Riso very much".
- Ledger, graph paper: "Ledger is a bit busy". Anything ruled across the whole page reads the same way.
- Nocturne, a night sky: "Nocturne is a bit much as a background."
- Kapua, only sky as an oil sketch: the critic found it read as a paint filter, and sat too close to Tussock's sky.
- Bach, the sunlit weatherboard wall of a bach, and Ukiyo-e, a woodblock print: of a round of eleven, Max kept nine, all but these: "I like them all except ukoe and maybe the last one [...] that's just a bit much."

## How a theme gets made

Max's words on the art, verbatim, are the brief's core: find them with `find`, and paste them in, since a `spawn` quote carries only words heard directly. Of the six, the first painting each agent made was most of what he loved: "The agents basically one-shotted it, and all the critics were just tweaking shit." So a theme is one shot, and the check is its only gate.

A theme paints the chat window only. The map's background is being redone separately ([todo](todo.md)): Max expects each area's to be its window painting's scene, redrawn in one style every theme shares, so a theme brings no map art of its own.

1. Distinct at the start. Whoever starts the work writes one line per new theme: its medium, idiom, era, palette, light or dark, and subject, each unlike the others and the set. A max-advocate checks the list for distinctness and taste before any painting.
2. One builder per theme, in parallel, each in its own clone, given this file, the contract, its line, Max's words and "How to design this" verbatim. It makes `theme-<name>.js` and its display face, and meets every bar of the check. No critic rounds.
3. A sheet for Max under `~/agent-harness-workspace/pages/`: each theme's chat window on a phone and a desktop with a plain chat over it, and its name, nothing else. He takes the ones he likes.
4. A PR adding the kept ones, each `theme-<name>.js`, its face, and its name in `THEMES` in `crates/core/src/design.rs`, the one list of themes; the dropped ones are deleted. A theme nobody has worn is the one the next new area takes. Another agent reviews it, and on its clean verdict the agent that opened it merges.

## Bars and practicalities

- `node dev/theme-check.mjs <name> [--size WxH]...` paints every agent slot and holds it to the bars, each bar's reason in its top comment, and writes the PNGs to look at; `--size` paints every slot at another window shape. The painting is composed for the window it is given, from a phone (about 0.45 wide to high) to a desktop chat card (about 1.05) and wider: `scene.column` is the text column, and `kit.textBox(scene)` the box text will scroll over, which the art keeps open, putting its subject in the gutters on a wide window (each gutter at least `GUTTER`, 48 px; the desktop card's are about 80) and at the foot on a phone. Each block of text lies on its own veil, which lightens (or on a dark theme darkens) the painting under it just enough for every ink to keep its bar, so text is readable by construction; the check counts how much of the text's box the veil had to flatten, in lightness or in colour (a veil greys a saturated ground as light as it), and fails a theme that is loud where text runs. It lays a sample page and a plain chat (a note, Max's bubble, a tool call, a fold, prose with a heading, link, table, list, quote and code, in a link too) over the painting as the face does, and holds every line against every pixel behind it: titles and body at 7:1, quiet text at 5:1, links and code at 4.5:1, marks at 3:1. Run with no theme named, it first fails when `THEMES` and the `theme-*.js` files differ, naming the extras on each side.
- A ground paints in a worker (`paint-worker.js`), as the face paints it: no `document` or `window`, `kit.canvas` for any canvas it needs, and lettering only in its own display face, which the worker loads first. The check paints through the same worker, so a ground that breaks any of these fails it. DevTools can't slow a worker, so the check multiplies the paint's script time by the phone's throttle (4) before holding it to the bar.
- Paint time moves with machine load, and several artists on one machine push it past the bar. Rerun when `/proc/loadavg` is low before trusting a miss.
- A new theme's display face is an OFL upright face no other theme uses (Harbour and Marama share Newsreader; a new theme needn't change that), its `weights` "400 700" if it ships as one static file (the contract says why), vendored as `crates/face-web/src/page/font-<family>.woff2`, with `font-<family>.OFL.txt` beside it. It sets the window's titles and headings, so it is subset to Basic Latin, Latin-1, Latin Extended-A (for macrons) and General Punctuation (dashes, curly quotes, the ellipsis: without them a title's "—" falls back to Georgia mid-line), keeping fonttools' default layout features: `pyftsubset <Family>.ttf --unicodes=U+0020-007E,U+00A0-017F,U+2000-206F,U+20AC,U+2122,U+2212 --output-file=font-<family>.ttf`. There is no pip on the machine, so no brotli for `--flavor=woff2`: compress the TTF with `/usr/bin/woff2_compress`.
- Scratch work (studies, renders, critiques) goes in `~/agent-harness-workspace/pages/<name>/`, never in the repo. Only the chosen theme's files go in the PR.
