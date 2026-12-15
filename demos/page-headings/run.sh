#!/usr/bin/env bash
# Page headings: two chats, in two themes, each write the same page body
# with a `#` heading, a `##` heading, a paragraph with bold words, a list,
# a table and a fold, and present it. Prints the problems `page_write`
# listed for that body, and screenshots each page at desktop (1280 wide)
# and phone (390 wide) size into $SHOTS (default
# demos/page-headings/shots.ignore). Fails if `page_write` lists a heading
# or bold as a problem. Runs on the test brain `page-headings`
# (dev/drive.mjs) on the scripted model, and leaves it serving:
# `node dev/drive.mjs down --brain page-headings` ends it.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain page-headings "${@:2}"; }
# A page run's output, without the console's rendering warnings.
quiet() { grep -vE 'warning \(rendering\)|^console, its last' || true; }
shots=${SHOTS:-$PWD/demos/page-headings/shots.ignore}
dir=$PWD/target/page-headings
mkdir -p "$shots" "$dir"
drive down --wipe
drive up scripted
body=$(cat <<'EOF'
# ah-graph builds 3 s slower than the other clones

It took **44 s against 38 to 41**, because **its cache missed once** on the first build of the day.

## Should ah-graph keep its own cache?

- Sharing it saves about 3 s a build.
- Its own cache keeps its experiments out of the others'.

| Clone | Build | Time |
| --- | --- | --- |
| ah-pageson | green | 41 s |
| ah-ui | green | 38 s |
| ah-graph | green | 44 s |

<details><summary>The log line each build ended on</summary>

```
Finished `dev` profile in 44.0s
```

</details>
EOF
)
write="tool page_write $(jq -cn --arg body "$body" '{body: $body}')
tool present {}"
# Each heading's and bold run's size, weight, style and face, as drawn.
styles='[...document.querySelectorAll(".sheet h2, .sheet strong")].map((e) => { const c = getComputedStyle(e); return `${e.tagName} ${c.fontSize} ${c.fontWeight} ${c.fontStyle} ${c.fontFamily.split(",")[0]}`; }).join("; ")'
failed=0
for theme in first second; do
  chat=$(drive chat chat "$dir" "$write")
  drive settle "$chat" --timeout 120
  look=$(curl -sk "https://localhost:$(cat .drive.ignore/page-headings/port)/view" | jq -r --arg id "$chat" '.rows[] | select(.Task.id == $id) | .Task.look.theme')
  echo "== chat $chat wears $look; page_write said:"
  said=$(drive log "$chat" --full | sed -n '/→ page_write/,/→ present/{/→/!p}')
  echo "$said"
  drive page --timeout 60 --size 1280x1500 open "$chat" text "builds 3 s slower" sleep 4000 shot "$shots/$look-desktop.png" \
    eval "$styles" | quiet
  drive page --timeout 60 --size 390x1700@2 open "$chat" text "builds 3 s slower" sleep 4000 shot "$shots/$look-phone.png" \
    eval "$styles" | quiet
  echo "== $shots/$look-desktop.png, $shots/$look-phone.png"
  if grep -qiE 'a heading, drawn|bold, drawn' <<<"$said"; then
    echo "FAIL: page_write listed a heading or bold as a problem" >&2
    failed=1
  fi
done
echo "end it with: node dev/drive.mjs down --brain page-headings"
exit "$failed"
