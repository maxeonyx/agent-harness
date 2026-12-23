//! A program whose calls are settled from outside, one at a time.
//!
//! Between two settlements a program runs until it can do nothing more, so
//! what it has asked for and what it says are a function of its source and
//! of the settlements it was given, in the order they were given. A host
//! that keeps both can stop holding the program at any time and make it
//! again by giving them again. That needs a sandbox with nothing else in
//! it that varies: a `Date` that tells no time (`date.js`), no randomness, nothing that watches the
//! garbage collector, and a limit on work counted in instructions, never in
//! time.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::thread;

use rquickjs::context::intrinsic::{
    Date, Eval, Json as JsonApi, MapSet, Promise as PromiseApi, Proxy, RegExp, RegExpCompiler,
    TypedArrays,
};
use rquickjs::function::Rest;
use rquickjs::promise::PromiseState;
use rquickjs::{
    CatchResultExt, CaughtError, Context, Ctx, Exception, Function, IntoJs, Object, Persistent,
    Promise, Runtime, Value, context::EvalOptions,
};
use serde_json::Value as Json;

use crate::{from_json, to_json};

/// A call the program made: the function it called, and with what.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub tool: String,
    pub input: Json,
}

/// How a call failed, as the program catches it: an `Error` with this
/// message, the call's `tool`, and each field of `value`, if it has any.
#[derive(Clone, Debug)]
pub struct Failed {
    pub message: String,
    pub value: Json,
}

/// How much a program may use.
#[derive(Clone, Copy)]
pub struct Limits {
    /// Of its heap, and again of what it prints, in bytes.
    pub memory: usize,
    /// Between two settlements, in the engine's own counts of 10,000
    /// instructions, so a program that ran within it always does.
    pub fuel: u64,
}

type Settler = (Persistent<Function<'static>>, Persistent<Function<'static>>);

#[derive(Default)]
struct Shared {
    asked: Vec<Asked>,
    /// By call: its promise's resolve and reject, until it is settled.
    settlers: Vec<Option<Settler>>,
    printed: Vec<String>,
    /// How many bytes it may still print.
    room: usize,
    /// Each promise that failed with nothing to catch it, and why.
    uncaught: Vec<(Persistent<Value<'static>>, String)>,
}

pub struct Program {
    // Dropped in this order: what holds the runtime's values first.
    main: Option<Persistent<Promise<'static>>>,
    shared: Rc<RefCell<Shared>>,
    context: Context,
    runtime: Runtime,
    /// How many of its calls [`Program::asked`] has given.
    given: usize,
    used: Rc<Cell<u64>>,
    /// Why the engine was interrupted, if it was.
    cut: Rc<Cell<Option<&'static str>>>,
    ended: Option<Result<Json, String>>,
}

impl Drop for Program {
    fn drop(&mut self) {
        self.main = None;
        let mut shared = self.shared.borrow_mut();
        shared.settlers.clear();
        shared.uncaught.clear();
    }
}

/// What the text of each kept value is run as, before its name.
const KEPT: &str = "kept:";

/// An error that ended a program, saying why if it is a kept function's that
/// used a variable of the program it was written in.
fn told(why: String) -> String {
    let mut lines = why.lines();
    let missing = lines.next().is_some_and(|l| l.ends_with(" is not defined"));
    match missing && lines.next().is_some_and(|l| l.contains(KEPT)) {
        true => format!(
            "{}\nA kept function is only its source: outside itself it sees only the functions here and what is kept with it. \
Pass in what it needs, or keep that too.",
            why.trim_end()
        ),
        false => why,
    }
}

impl Program {
    /// Run `source`, the body of an async function, until it waits or
    /// ends. Its only way out is `tools`, each a function of one argument
    /// that returns a promise. `stop` ends it wherever it is.
    pub fn start(
        source: &str,
        tools: &[String],
        limits: Limits,
        stop: impl Fn() -> bool + 'static,
    ) -> Result<Program, String> {
        let runtime = Runtime::new().map_err(|e| e.to_string())?;
        runtime.set_memory_limit(limits.memory);
        let used = Rc::new(Cell::new(0));
        let cut = Rc::new(Cell::new(None));
        runtime.set_interrupt_handler(Some(Box::new({
            let (used, cut) = (used.clone(), cut.clone());
            move || {
                used.set(used.get() + 1);
                if used.get() > limits.fuel {
                    cut.set(Some("it ran for too long without waiting for a call"));
                } else if stop() {
                    cut.set(Some("it was stopped"));
                }
                cut.get().is_some()
            }
        })));
        // Everything but `performance` and `WeakRef`.
        let context = Context::custom::<(
            Date,
            Eval,
            RegExpCompiler,
            RegExp,
            JsonApi,
            Proxy,
            MapSet,
            TypedArrays,
            PromiseApi,
        )>(&runtime)
        .map_err(|e| e.to_string())?;
        let shared = Rc::new(RefCell::new(Shared {
            room: limits.memory,
            ..Shared::default()
        }));
        runtime.set_host_promise_rejection_tracker(Some(Box::new({
            let shared = shared.clone();
            move |ctx, promise, why, handled| {
                if !handled {
                    // Reading why it failed may run the program's own code.
                    let why = match Exception::from_value(why.clone()) {
                        Ok(thrown) => told(thrown.to_string()),
                        Err(_) => to_json(&ctx, why).map_or_else(|e| e, |j| j.to_string()),
                    };
                    let uncaught = (Persistent::save(&ctx, promise), why);
                    shared.borrow_mut().uncaught.push(uncaught);
                    return;
                }
                (shared.borrow_mut().uncaught)
                    .retain(|(p, _)| p.clone().restore(&ctx).is_ok_and(|p| p != promise));
            }
        })));
        let main = context.with(|ctx| {
            globals(&ctx, tools, &shared, limits.memory)
                .catch(&ctx)
                .map_err(|e| e.to_string())?;
            // Not by `eval`'s own wrapping, so a syntax error is the program's.
            let promise: Promise = ctx
                .eval(format!("(async () => {{{source}\n}})()"))
                .catch(&ctx)
                .map_err(|e| e.to_string())?;
            Ok::<_, String>(Persistent::save(&ctx, promise))
        });
        let mut program = Program {
            main: None,
            shared,
            context,
            runtime,
            given: 0,
            used,
            cut,
            ended: None,
        };
        match main {
            Ok(main) => {
                program.main = Some(main);
                program.settled();
            }
            Err(why) => program.ended = Some(Err(program.cut.get().map_or(why, str::to_owned))),
        }
        Ok(program)
    }

    /// The calls it has made since this was last asked, in the order it
    /// made them.
    pub fn asked(&mut self) -> Vec<Asked> {
        let shared = self.shared.borrow();
        let asked = shared.asked[self.given..].to_vec();
        self.given = shared.asked.len();
        asked
    }

    /// Settle its `n`th call and run on. False for a call it has not made,
    /// or that is settled already.
    pub fn settle(&mut self, n: usize, outcome: Result<Json, Failed>) -> bool {
        let settler = (self.shared.borrow_mut().settlers.get_mut(n)).and_then(Option::take);
        let Some((resolve, reject)) = settler else {
            return false;
        };
        self.used.set(0);
        let tool = self.shared.borrow().asked[n].tool.clone();
        let settled = self.context.with(|ctx| {
            let settled = || match &outcome {
                Ok(value) => (resolve.restore(&ctx)?).call::<_, ()>((from_json(&ctx, value)?,)),
                Err(failed) => {
                    let error = Exception::from_message(ctx.clone(), &failed.message)?;
                    error.set("tool", tool)?;
                    for (field, value) in failed.value.as_object().into_iter().flatten() {
                        error.set(field.as_str(), from_json(&ctx, value)?)?;
                    }
                    (reject.restore(&ctx)?).call((error.into_js(&ctx)?,))
                }
            };
            settled().catch(&ctx).map_err(|e| e.to_string())
        });
        match settled {
            Ok(()) => self.settled(),
            Err(why) => self.ended = Some(Err(why)),
        }
        true
    }

    /// Run what can run, then see whether it ended: at once if it threw,
    /// or once it has returned and its last call is settled.
    fn settled(&mut self) {
        // The engine counts instructions, and a job is mostly not those.
        let mut jobs = 0u32;
        while self.cut.get().is_none() && self.runtime.is_job_pending() {
            jobs += 1;
            if jobs.is_multiple_of(100) {
                self.used.set(self.used.get() + 1);
            }
            // A job that throws rejects its promise, which is seen below.
            let _ = self.runtime.execute_pending_job();
        }
        if let Some(why) = self.cut.get() {
            self.ended = Some(Err(why.into()));
        }
        if self.ended.is_some() {
            return;
        }
        let waits = (self.shared.borrow().settlers.iter()).any(Option::is_some);
        let main = self.main.clone().expect("kept until it is dropped");
        self.ended = self.context.with(|ctx| {
            let main = match main.restore(&ctx) {
                Ok(main) => main,
                Err(e) => return Some(Err(e.to_string())),
            };
            match main.state() {
                PromiseState::Pending if waits => None,
                PromiseState::Pending => {
                    Some(Err("it waits for something that can never come".into()))
                }
                PromiseState::Resolved if waits => None,
                PromiseState::Resolved | PromiseState::Rejected => Some(
                    match main.result::<Value>().expect("it is settled").catch(&ctx) {
                        // One of its own that it never awaited failed.
                        Ok(value) => match self.shared.borrow().uncaught.first() {
                            Some((_, why)) => Err(why.clone()),
                            None => to_json(&ctx, value),
                        },
                        Err(e) => Err(told(e.to_string())),
                    },
                ),
            }
        });
    }

    /// What it returned, or why it failed, once it has ended.
    pub fn ended(&self) -> Option<&Result<Json, String>> {
        self.ended.as_ref()
    }

    /// Each `console.log`, its arguments joined by spaces.
    pub fn printed(&self) -> Vec<String> {
        self.shared.borrow().printed.clone()
    }
}

fn globals<'js>(
    ctx: &Ctx<'js>,
    tools: &[String],
    shared: &Rc<RefCell<Shared>>,
    memory: usize,
) -> rquickjs::Result<()> {
    let globals = ctx.globals();
    ctx.eval::<(), _>(include_str!("date.js"))?;
    for tool in tools {
        let (name, shared) = (tool.clone(), shared.clone());
        let call = Function::new(ctx.clone(), move |ctx: Ctx<'js>, args: Rest<Value<'js>>| {
            let input = match args.0.into_iter().next() {
                Some(input) => {
                    to_json(&ctx, input).map_err(|e| Exception::throw_message(&ctx, &e))?
                }
                None => Json::Object(Default::default()),
            };
            let (promise, resolve, reject) = Promise::new(&ctx)?;
            let mut shared = shared.borrow_mut();
            shared.asked.push(Asked {
                tool: name.clone(),
                input,
            });
            shared.settlers.push(Some((
                Persistent::save(&ctx, resolve),
                Persistent::save(&ctx, reject),
            )));
            Ok::<_, rquickjs::Error>(promise)
        })?;
        globals.set(tool.as_str(), call)?;
    }
    keeping(ctx, memory)?;
    let shared = shared.clone();
    let log = Function::new(ctx.clone(), move |ctx: Ctx<'js>, args: Rest<Value<'js>>| {
        let line = crate::line(&ctx, args);
        let mut shared = shared.borrow_mut();
        match shared.room.checked_sub(line.len() + 1) {
            Some(room) => shared.room = room,
            None => {
                return Err(Exception::throw_message(
                    &ctx,
                    "it printed too much to keep",
                ));
            }
        }
        shared.printed.push(line);
        Ok(())
    })?;
    let console = Object::new(ctx.clone())?;
    console.set("log", log)?;
    globals.set("console", console)
}

/// `keep` and `kept` as `keep.js` has them, over the calls of those names.
fn keeping<'js>(ctx: &Ctx<'js>, memory: usize) -> rquickjs::Result<()> {
    let mut options = EvalOptions::default();
    options.filename = Some("keep".into());
    let keep: Function = ctx.eval_with_options(include_str!("keep.js"), options)?;
    keep.call((
        Function::new(
            ctx.clone(),
            |ctx: Ctx<'js>, text: String, name: String, scope: Object<'js>| {
                make(&ctx, &text, &name, scope)
            },
        )?,
        Function::new(ctx.clone(), |text: String| text.len() as f64)?,
        Function::new(ctx.clone(), move |sources: BTreeMap<String, String>| {
            // On a stack of its own, and with memory left for a program's work.
            let loaded = thread::spawn(move || loads(sources, memory / 4 * 3)).join();
            loaded
                .unwrap_or_else(|_| Err("it could not be tried".into()))
                .err()
        })?,
    ))
}

/// The value a kept text makes. Its functions see each field `scope` has by
/// the time they run as a variable.
fn make<'js>(
    ctx: &Ctx<'js>,
    text: &str,
    name: &str,
    scope: Object<'js>,
) -> rquickjs::Result<Value<'js>> {
    let mut options = EvalOptions::default();
    options.filename = Some(format!("{KEPT}{name}"));
    // `keep.js` ends each function's text with a line's end, and has no other.
    // Data has nothing to see, and is made in less memory outside a function.
    if !text.contains('\n') {
        return ctx.eval_with_options(text, options);
    }
    // Only code that isn't strict may say `with`. The text itself is.
    options.strict = false;
    let made: Function = ctx.eval_with_options(
        format!("($kept)=>{{with($kept)return(()=>{{\"use strict\";return {text}\n}})()}}"),
        options,
    )?;
    made.call((scope,))
}

/// Whether all of `sources` can be made in this much `memory`, by doing it.
fn loads(sources: BTreeMap<String, String>, memory: usize) -> Result<(), String> {
    let runtime = Runtime::new().map_err(|e| e.to_string())?;
    runtime.set_memory_limit(memory);
    let context = Context::full(&runtime).map_err(|e| e.to_string())?;
    context.with(|ctx| {
        let mut made = Vec::new();
        for (name, text) in sources {
            let value = Object::new(ctx.clone()).and_then(|none| make(&ctx, &text, &name, none));
            made.push(value.catch(&ctx).map_err(|e| match e {
                CaughtError::Exception(e) => format!("`{name}`: {e}"),
                _ => "it takes too much memory".into(),
            })?);
        }
        Ok(())
    })
}
