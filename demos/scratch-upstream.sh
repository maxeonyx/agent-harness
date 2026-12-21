# shellcheck shell=bash disable=SC2154 # $repo, $name and $work are the demo's
# Sourced by the demos that relaunch a throwaway long-lived brain onto
# commits of their own, with $repo, $name (the brain) and $work set.
#
# scratch_upstream makes $work/upstream.git, whose main is this clone's
# HEAD, and $work/clone, a clone of it to commit to, and makes it the
# brain's `main`: the machine's builder clone (dev/build) gets a remote
# named for the brain, fetched here, which relaunch reads the brain's main
# from (and fetches again unless its target is stored: dev/build fetch).
# scratch_end, which a demo runs on EXIT, removes the remote.
#
# Commits made here have a fixed author and dates, so each run of a demo
# makes the same commits, and a run after the first finds their builds in
# the store (dev/build) and builds nothing.
export GIT_AUTHOR_NAME=demo GIT_AUTHOR_EMAIL=demo@localhost GIT_AUTHOR_DATE=2026-01-01T00:00:00Z
export GIT_COMMITTER_NAME=demo GIT_COMMITTER_EMAIL=demo@localhost GIT_COMMITTER_DATE=2026-01-01T00:00:00Z

scratch_upstream() {
    git init -q --bare "$work/upstream.git"
    git -C "$repo" push -q "$work/upstream.git" HEAD:refs/heads/main
    git clone -q "$work/upstream.git" "$work/clone"
    builder=$("$repo/dev/build" fetch)
    git -C "$builder" config "remote.$name.url" "$work/upstream.git"
    git -C "$builder" config "remote.$name.fetch" "+refs/heads/*:refs/remotes/$name/*"
    git -C "$builder" fetch -q "$name"
}

scratch_end() {
    git -C "$builder" remote remove "$name"
}
