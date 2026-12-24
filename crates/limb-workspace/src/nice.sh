#!/usr/bin/env bash
# `nice`, as agents' commands find it: the real one, after moving to a
# cgroup for its call in harness.slice/harness-nice. Niceness is weighed only
# within a cgroup, and every agent's commands have one of their own, all of
# weight 100, so by itself `nice` gives way to the agent's own other work
# and to nobody else's. There, it gives way to every other agent's too. The
# limb writes this file and ends what is left there with its call (nice.rs).
{
    IFS= read -r harness_at </proc/self/cgroup
    if [[ $harness_at =~ ^0::(.*/harness\.slice)/.*/(harness-call-[^/]+)\.scope$ ]]; then
        harness_to=/sys/fs/cgroup${BASH_REMATCH[1]}/harness-nice
        [[ -d $harness_to ]] || { mkdir "$harness_to" && echo 10 >"$harness_to/cpu.weight"; }
        harness_to+=/${BASH_REMATCH[2]}
        [[ -d $harness_to ]] || mkdir "$harness_to"
        echo $$ >"$harness_to/cgroup.procs"
    fi
} 2>/dev/null
exec -a nice '@nice@' "$@"
