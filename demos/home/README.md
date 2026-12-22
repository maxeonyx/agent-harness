# home: the harness for everyday work

`demos/home/run.sh` is `dev/serve home 4320`, then http://localhost:4320: one long-lived brain on one database, kept in `~/.local/share/agent-harness/home/`. The top comment of `dev/serve` says how it builds, relaunches, follows main and is retired. Another brain: `NAME=try PORT=4460 demos/home/run.sh`.

- **+** (or a double-click on the map) opens a new chat. Send stages what is in its box, and Send with the box empty starts it.
- A chat waits on Max whenever its turn ends, until he says it is done; the tab's title counts the chats whose move is his.
- **Ctrl+K** (or **/**) finds a chat by its name or by anything said in it.
- What the agents get is in `roles/`: each role's prompt, model, effort and tool sets. `roles/skills.txt` lists which of Max's skills they are offered.

The model and dictation use the harness's own claude.ai login, in `~/.local/share/agent-harness/login.sqlite`, for every brain on the machine that names no other with `--login DB`. To sign in once: **Sign in** along the bottom of the page, or `cargo run --locked -q -p harness-provider --bin harness-api -- login`, which prints the URL, then `... -- login CODE`. Until then every task waits, and says so.

`sample.wav` (13 s of Piper speech) is what `demos/dictation-head` dictates; `speak.sh` regenerates it from `sample.txt`.
