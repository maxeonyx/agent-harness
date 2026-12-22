#!/bin/sh
# The composer, on the scripted test brain `composer`, with a long draft in
# a chat's box. Watch, in the shots and then in the page it leaves up:
#
# - Attach and send are stacked at the box's right; the words wrap clear of
#   them, and the box's scrollbar is at its own right edge.
# - Model and effort are one pill split in two: each half fills on hover and
#   opens a menu in the page's style (the model's says what changing it
#   rereads).
# - Resting the mouse on anything with a hint (the pill, send, the card's
#   close) shows it in the page's style, not the browser's.
# - Every close X (the card's, a file viewer's, an attachment's) is centred
#   in its button.
set -eu
cd "$(dirname "$0")/../.."
long=$(i=0; while [ $i -lt 30 ]; do printf 'Line %s of a draft long enough that the box scrolls. ' $i; i=$((i + 1)); done)
node dev/drive.mjs down --brain composer --wipe
node dev/drive.mjs up --brain composer
out=$(node dev/drive.mjs page --brain composer chat chat "say Hello." reply sleep 500 \
  type ".compose textarea" "$long" shot demos/composer/draft.ignore.png \
  hover ".tune .pick" sleep 700 shot demos/composer/hint.ignore.png \
  click ".tune .pick" sleep 200 shot demos/composer/menu.ignore.png)
echo "$out"
chat=$(echo "$out" | sed -n 's/^chat //p')
node dev/drive.mjs page --brain composer --size phone open "$chat" sleep 500 \
  click ".tune .pick @2" sleep 200 shot demos/composer/phone.ignore.png
echo "open its link above (shots: demos/composer/draft.ignore.png, hint.ignore.png, menu.ignore.png, phone.ignore.png)"
echo "end it with: node dev/drive.mjs down --brain composer"
