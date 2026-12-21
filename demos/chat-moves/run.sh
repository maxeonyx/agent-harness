#!/bin/sh
# Edit, a message's versions and going back, on a fresh test brain on the
# scripted model, so nothing is paid for. His message sent again through
# Edit (staged, then sent, as the box takes it) is a second version, as
# its time differs, and the demo goes back to the first. The brain stays
# running for you: open the link it prints, and see README.md.
set -eu
cd "$(dirname "$0")/../.."
edit='.log button[title^="Edit this message"]'
node dev/drive.mjs down --brain chat-moves --wipe
node dev/drive.mjs up --brain chat-moves
node dev/drive.mjs page --brain chat-moves \
  chat chat "vary A four-word poem." reply \
  click "$edit" click ".compose .go.send" click ".compose .go.send" reply text "2/2" shot demos/chat-moves/versions.ignore.png \
  click '.versions button[title="The version before"]' text "1/2" shot demos/chat-moves/back.ignore.png
echo "open its link above (shots: demos/chat-moves/versions.ignore.png, back.ignore.png)"
echo "end it with: node dev/drive.mjs down --brain chat-moves"
