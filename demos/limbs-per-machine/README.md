# One limb per machine

```sh
demos/limbs-per-machine/run.sh
```

Four chats on a scripted test brain (`limbs-per-machine`), working in three directories, one nested in another: A in `a/`, C in `a/nested/`, and S and D in `b/`, a git repo. All of them are run by one `harness-limb serve` process, the brain's limb on this machine; each command runs in a systemd scope of its own (`harness-call-<call>.scope`) inside its agent's slice (`harness-<task>.slice`). What it shows, in order:

- `systemctl --user list-units 'harness-*'` while three commands run: one limb scope, three call scopes, three agent slices (D's spawn runs in the brain, so D has none). A scope's description is its chat's name and its command.
- The limb's resident memory.
- S ran `setsid sleep 4242 & sleep 4243`. Max abandons S with no time to tidy: both sleeps are gone, the one that escaped with `setsid` too, because the call's scope is stopped.
- A read `nested/note.txt`; C, in `a/nested/`, overwrote it. One limb keeps the file versions of every directory, so A's next request carries a notice that the file changed.
- D spawns an engineer on branch `x` from `origin/nope`, which doesn't exist. The child waits, `starting`, with git's words, while A and C finish.

The brain stays up after; end it with `node dev/drive.mjs down --brain limbs-per-machine`.
