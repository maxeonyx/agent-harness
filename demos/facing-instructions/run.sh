#!/usr/bin/env bash
# Max's instructions for agents that talk with him (the block of his
# ~/.claude/CLAUDE.md between `<!-- For agents that talk with me -->` and
# `<!-- For every agent -->`) reach a chat, which faces him, and not a
# browser-max agent the chat starts. Prints, for each one's first request,
# which role it is and whether it has the every-agent part (the reCAPTCHA
# line) and the Max-facing part (echo back first). Scripted: no model call.
set -euo pipefail
cd "$(dirname "$0")/../.."
node dev/drive.mjs down --brain facing-instructions --wipe
node dev/drive.mjs up --brain facing-instructions --browser 'browser:max=keeper:no-keeper.invalid/Max'
dir=$PWD/.drive.ignore/facing-instructions/dir
mkdir -p "$dir"
chat=$(node dev/drive.mjs chat --brain facing-instructions chat "$dir" 'tool spawn {"start":{"browser-max":[{"name":"b","mandate":"say done"}]}}
say spawned')
node dev/drive.mjs settle --brain facing-instructions "$chat" >/dev/null
sqlite3 -readonly -header -column .drive.ignore/facing-instructions/brain.sqlite "
select case when instr(bytes, 'You do the browser part') > 0 then 'browser-max' else 'chat' end as role,
       instr(bytes, 'Get through what stands between you') > 0 as every_agent_part,
       instr(bytes, 'Echo back first') > 0 as max_facing_part
from value where instr(bytes, 'Max''s own instructions, for every agent') > 0"
echo
echo "end it with: node dev/drive.mjs down --brain facing-instructions"
