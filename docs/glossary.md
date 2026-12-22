# Glossary

The words the vision, the plan and Max use. Where the code names a thing differently, the last column says so; the difference is the vision's naming waiting to reach the code, unless the row says otherwise. A cell starting `Differs:`, `Partly:` or `Not built` is a gap, and the dashboard lists it.

## The running system

| Term | Meaning | In code |
|---|---|---|
| Brain | The one process that owns model calls, storage and decisions for a domain. Faces and limbs connect to it. It is a limb too: it hosts the harness's own tool sets. | `crates/brain` |
| Limb | A process the harness gets onto a machine, as one user, so that agents can do things there: one per brain, machine and user, whatever directories its agents work in. What it does varies with the tool sets it offers. Infrastructure, not part of the agent model. It outlives a brain restart. | `limb::Limb`; one `harness-limb serve` per brain, machine and user (`crates/limb`, `crates/limb-machine`) |
| Edge keeper | The one process on Max's PC, in his desktop session, that holds the harness's connection to his everyday Edge, clicking Edge's Allow prompt itself once per Edge start, and shares it with the browser tool sets of every brain, each seeing one profile. Infrastructure like a limb, but one per Windows user, outliving harness builds. | `crates/edge`: a Windows task on his home PC, the user unit `harness-edge.service` in the VM of his work PC. |
| Face | What Max sees and acts through: the page, on the PC or the phone. Each tab is a replica. | `crates/face-web`, `crates/face-tab` |
| Domain | A sphere of Max's obligations (home, work) with one attention: its own brain, queue, priority document and data. | Not built. |
| Area | A mode of Max's life within a domain (hobby programming, life admin, Kibra's study), with a main agent that owns its work. | Not built. |
| Tool set | A named set of tools and the instructions for using them, offered by a limb and held by roles: currently `workspace` (files in the working directory), `shell` (a shell there), `config` (Max's own instructions and skills), `web`, `meta`, `max` (the tools and instructions of a task facing Max), `browser`, `builds`. A kind can have instances, each bound to one thing: `browser:max` and `browser:kibra` are the browser tools in Max's and Kibra's profiles of his Edge, and a role holds at most one of a kind. | `limb::ToolSet`, offered by a limb as a `limb::Offer`; `harness_limb::ToolSet` runs one; an instance's kind is `limb::kind`. |
| Build | One compiled version of the harness, named by the hash of its executable. A supervisor starts a new build beside the old and rolls back if it fails. | `build::BuildId`, `crates/limb-builds` |
| Program | Everything a session's behaviour depends on that can change under it: how its records fold, its policy, how its requests are written. No I/O, so it can later load as WASM. | `crates/program` |

## Data

| Term | Meaning | In code |
|---|---|---|
| Substrate | The data layer under the harness: every replica logs its own records, and views are derived from them. Structure S1. | `crates/substrate` |
| Replica | Anything that keeps its own log of records and syncs it with the others: a brain, a limb, a browser tab. One process can host several. | `id::ReplicaId` |
| Record, fact | One thing that happened, stored in a replica's log: a message sent, a tool call ended, a draft edited. A record carries a fact. | `schema::Record`, `fact::Fact` |
| Value | Immutable bytes named by their hash: a system prompt, a tool result, a pasted image. Facts name values. | `id::ValueId`, `value::Bytes` |
| View | Rows derived from records, such as the task tree a tab shows. Everything a person or an agent sees is a view. | `state::State` and its methods; the face's `/view` |
| Fold | Reading records in order to build the current state. | `schema::Harness` |
| Durability | How long a kind of fact is kept: never, until processed, current state only, for a context or session, or forever. | Partly: `substrate::Durability` has only `Latest` (current state only) and `Kept` (forever); never-stored data is `Live`. |

## Agents and work

| Term | Meaning | In code |
|---|---|---|
| Task | Anything asynchronous with one owner: a process, a request, a tool call, an agent, a chat. Everything that runs is a task in one tree. | Differs: `task::Task` is one agent working toward a result. Requests and calls have their own types (below). |
| Role | The abstract kind of agent: its system prompt, the tool sets it holds (with their instructions and skills), its model and effort, and the roles it can start. It names no limb and no directory. | `role::Role`, its tool sets in `tools`; `role::Binding` finds them on limbs for one agent |
| Meta role | A role that holds only the brain's tool sets: its agents have no working directory and need no process anywhere. | Not built. |
| Capability | Something an agent can do because its role gives it: a tool set it holds, or a role it can start, which is how it delegates. A tool it holds always works, with no filter or prompt on top. An agent that needs more asks for it. | Partly: `role::Role::tools` and `role::Role::starts`; asking for more is not built. |
| Sandbox | A smaller world given whole, such as a JS engine that reaches only its host's functions: full control of that world, not a filter on a bigger one. | Partly: `crates/script` runs one; no shell is sandboxed. |
| Agent | The concrete one: a context, a working directory and a role. A model working in a loop toward a result. | `task::Task` |
| Working directory | Where an agent's shell and file tools run, on one limb: given when the agent is created and copied to its forks. The agent moves to another with `compact_and_continue`'s `dir`, which roots it afresh there, so its instructions are that directory's. | `task::Task::workdir`, a `limb::Workdir` |
| Chat | An agent Max started or opened: user-facing. It waits on him whenever its turn ends, and only he says it is done, in words its agent marks with `done`. | `task::Mode::UserFacing`; `task::TaskEvent::Close`; `state::Waiting::Max` |
| Request | One call to the model. | `model_call::ModelCall` |
| Call | One tool call. | `call::Call` |
| Scope | The set of tasks a spawn starts. In a foreground spawn the parent makes no further decision until every result is in; in a background spawn it carries on and joins later. | Partly: `task::Scope`, owned by its spawn call; every spawn is foreground. |
| Message, watch | The two relationships between tasks that own nothing. A message is words delivered to a live task. A watch wakes a task when work it doesn't own settles or is abandoned; one that would close a circle of waits is refused. | A message is `message::Message`; a watch is not built. |
| Hold | Using a resource (a clone, a tab, a dev server) without owning it; the resource is cleaned up after its last holder ends. | Not built. |
| Fork | A child agent that starts from its parent's context, sharing its cache, and returns a summary. | `task::Origin::Fork` |
| Aside | A user-facing child Max opened while its parent waited on other children, before his words reached a waiting task directly. | In records from before only: `task::Origin::Aside`. |
| Compaction | An agent starting its context again from a new root with only what it brings, and carrying on as the same agent. Not "handover": Max, "It is too othering". | `task::Compaction` |
| Package | What an agent brings through a compaction: its note, and the calls it makes beside it with their results. How the task began and the last that was said to it come by themselves. | `program::carry` |
| Initialise, refurbish | With compaction, the three things done to a context. Initialising writes its system prompt: for a new task, a compaction or a refurbishment. Refurbishing transforms the existing context to use fewer tokens without compacting it, with code and perhaps a utility model. Not "rebuild". | Partly: initialising is `program::render::root`; refurbishing is not built. |
| Context | The immutable, content-addressed tree of exactly what was sent to the model. | `context::Entry`, `context::EntryId` |
| Notice | A dated message telling an agent that something in its context changed after a turn. | `resource::Change`, `state::State::stale` |
| Pause, stop, interrupt, abandon | Max's ways to get in the way of work. Pause freezes a subtree at once and spends nothing, cutting nothing. Stop cuts one agent's response and running calls and holds it for him. Interrupt cuts them and sends at once with his waiting words. Abandon says the work is no longer needed, then tidies up and ends, reaching everything below. | `task::Pause`; `task::Drain::Stop` (records name it `Halt`); `task::Drain::Interrupt`; `task::Drain::Abandon`; `core/src/cancel.rs` |
| Take back | Max withdrawing words he sent that no request has read yet; they return to his box. | `task::TaskEvent::Unsent` |
| Tidy-up turn | One last request to a stopped agent, asking it to report and clean up. | |
| Drain | On shutdown, waiting for requests already streaming before exiting, so they aren't paid for twice. Ctrl-C once drains; twice kills. | |

## Max

| Term | Meaning | In code |
|---|---|---|
| Staging box | The box Max types and dictates into. Send with words in it stages them, as a part above a divider; Send with it empty sends every staged part, at the agent's next request. | `draft::Draft`, then `delivery::Delivery` |
| The user turn | Max contributing to a chat the way an agent does: what he opens, runs or edits is attached to the conversation. | Partly: `fact::Fact::Seen` |
| Map, card | The page's top level is a map of every agent and chat; a card is a chat opened in place on it. Finished work folds once Max has seen it: a folded subtree is one node, a folded project an archive card. | `crates/face-web/src/page` |
| Question, user action | What an agent needs from Max, as a page it presents plus a node on the graph that the agent depends on, answered by talking. An action asks him to do something, often through a link out, and is implicitly a question. | Not built. |
| Attention scheduler | A standing agent per domain that orders Max's queue, says why, and learns from his disagreement. | Not built: the queue is oldest first (`state::State::queue`). |
| Action lock | Max acts on one tree at a time in each domain; the scheduler moves it. | `attention::Focus` |

## Running it

| Term | Meaning | In code |
|---|---|---|
| Home brain | The long-lived brain Max uses every day, on an installed build. | A `dev/serve` unit |
| Dogfood brain | A long-lived brain this project's own agents work on, so the harness is used to build itself. | `dev/serve dogfood 4327` |
| Test brain | A throwaway brain, on the scripted model unless told, for trying a change. | `dev/drive.mjs` |
| Round | One batch of feature work run on the dogfood brain by an orchestrator there, ending in changes merged into main and a report. | |
| Mandate | The first message a task starts with: what it is for. | |
| `act` | A command that does what Max does at a tab (start a chat, Done, stop, abandon), for scripts and demos. | `crates/brain/examples/act.rs` |
| Relaunch | Replacing a running brain with a new build: drain, start the new build on the same database, roll back if it fails. | `crates/limb-builds/src/relaunch.rs` |
| Rehearsal | Trying the new build beside the running one before a relaunch, only reading the database, so a build that won't start changes nothing. | `rehearse` in `relaunch.rs` |
| Candidate | A relaunch's one start of a new build on the live database: it writes nothing until its gate passes. | `build::Start`, `crates/brain/src/gate.rs` |
| Gate | What a new build checks before it is trusted: all of it in the rehearsal, and what opening takes again as it takes over. | `build::Pathway`, `crates/brain/src/gate.rs` |

## The plan

| Term | Meaning |
|---|---|
| Structure | One of the six building blocks (S1 to S6): the substrate, the task tree, contexts as values, roles, agents and limbs, replicas and versions, Max's attention. Every requirement should be an instance of one. |
| Milestone, rung | A step in the plan, A to F, named by what Max can do when it lands. B to F are rungs: one structure each, built with full discipline. A is the feature track, built fast on what exists. |
| Spine | The work that moved `main` onto the substrate: milestone B. Not a part of the running system. |
| Spike | A branch that tests one thesis against a few aspects and is never merged; its result carries what it learned. |
| Advocate | The `max-advocate` agent: answers as Max would when he is away, from its model of him. |
| Orchestrator, designer, engineer | This project's agent roles; [`AGENTS.md`](../AGENTS.md#how-the-work-runs) says what each does. |
