//! `browser` and `page`, which only contexts from before the tab's actions
//! were tools of their own hold: a script that drives tabs in a sandbox of
//! its own, and JavaScript in one page.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use harness_limb::lock;
use harness_runtime::Cancel;
use serde_json::{Value as Json, json};

use crate::step::{Answer, Used};
use crate::{COMMAND, Inner, LOOKED, QUIET, Until, Who, shown};

/// How long a `browser` script may run.
const SCRIPT: Duration = Duration::from_secs(120);

/// The JavaScript a `browser` script runs after, over the host's
/// functions (`__`-named).
const PRELUDE: &str = r#"
function tabs() { return __tabs(); }
function tab(name) {
  const t = String(name);
  __find(t);
  const expr = (f, args) => typeof f === 'function' ? `(${f})(...${JSON.stringify(args)})` : String(f);
  return {
    name: t,
    goto: (url) => __goto(t, String(url)),
    eval: (f, ...args) => __eval(t, expr(f, args)),
    click: (what, y) => typeof what === 'number' ? __click(t, what, Number(y)) : __click(t, String(what)),
    type: (text) => __type(t, String(text)),
    look: (selector) => __look(t, selector ?? null),
    accept: (text) => __accept(t, String(text ?? '')),
    front: () => __front(t),
    fill: (selector, text) => __fill(t, String(selector), String(text)),
    press: (key) => __press(t, String(key)),
    waitFor: (what, ms) => __wait(t, typeof what === 'function' ? expr(what, []) :
      `document.querySelector(${JSON.stringify(String(what))})`, ms ?? 10000),
    url: () => __eval(t, 'location.href'),
    title: () => __eval(t, 'document.title'),
    text: (selector) => __eval(t, selector ?
      `document.querySelector(${JSON.stringify(String(selector))})?.innerText ?? null` : 'document.body.innerText'),
  };
}
"#;

impl Inner {
    /// A `browser` call: the agent's script, with the tabs it may use, then
    /// what happened in those it used.
    pub(crate) fn browser(
        self: &Arc<Self>,
        who: Who,
        input: &Json,
        cancel: &Cancel,
        touched: &mut Vec<String>,
    ) -> Result<String, String> {
        let body = input["script"].as_str().unwrap_or_default();
        self.connect()?;
        let tabs = self.targets_of(who);
        let used = Rc::new(RefCell::new(Vec::<Used>::new()));
        // A function on a tab: its target, the rest of the arguments, and
        // what it did there, if it says.
        type On = fn(&Inner, &str, &[Json], &Cancel) -> Result<(Json, Option<String>), String>;
        let on = |f: On| -> harness_script::Host {
            let (this, used, cancel) = (self.clone(), used.clone(), cancel.clone());
            Rc::new(move |args: &[Json]| {
                let name = args.first().and_then(Json::as_str).unwrap_or_default();
                let known = used.borrow().iter().position(|u| u.name == name);
                let at = match known {
                    Some(at) => at,
                    None => {
                        let begun = this.begin(who, name, None)?;
                        used.borrow_mut().push(begun);
                        used.borrow().len() - 1
                    }
                };
                let target = used.borrow()[at].target.clone();
                let (value, did) = f(&this, &target, &args[1..], &cancel)?;
                used.borrow_mut()[at].did.extend(did);
                Ok(value)
            })
        };
        fn word(args: &[Json], i: usize) -> &str {
            args.get(i).and_then(Json::as_str).unwrap_or_default()
        }
        let listed = {
            let this = self.clone();
            Rc::new(move |_: &[Json]| {
                this.connect()?;
                Ok(this.listed(who).value.unwrap_or_default())
            })
        };
        let functions: Vec<(&str, harness_script::Host)> = vec![
            ("__tabs", listed),
            ("__find", on(|_, _, _, _| Ok((Json::Null, None)))),
            (
                "__goto",
                on(|this, target, args, cancel| {
                    this.goto(target, word(args, 0), cancel)?;
                    Ok((Json::Null, Some(format!("went to {}", word(args, 0)))))
                }),
            ),
            (
                "__eval",
                on(|this, target, args, _| Ok((this.evaluate(target, word(args, 0))?, None))),
            ),
            (
                "__look",
                on(|this, target, args, _| {
                    let call = format!("look({}, {LOOKED})", args.first().unwrap_or(&Json::Null));
                    Ok((this.ask(target, &call)?, None))
                }),
            ),
            (
                "__click",
                on(|this, target, args, _| {
                    let hit = this.click(target, args)?;
                    Ok((hit.clone().into(), Some(format!("clicked {hit}"))))
                }),
            ),
            (
                "__type",
                on(|this, target, args, _| {
                    let into = this.focused(target)?;
                    this.type_text(target, word(args, 0))?;
                    let n = word(args, 0).chars().count();
                    Ok((
                        Json::Null,
                        Some(format!("typed {n} characters into {into}")),
                    ))
                }),
            ),
            (
                "__fill",
                on(|this, target, args, _| {
                    let held = this.fill(target, word(args, 0), word(args, 1))?;
                    Ok((held.clone().into(), Some(format!("filled {held}"))))
                }),
            ),
            (
                "__press",
                on(|this, target, args, _| {
                    let into = this.focused(target)?;
                    this.press(target, word(args, 0))?;
                    Ok((
                        Json::Null,
                        Some(format!("pressed {} in {into}", word(args, 0))),
                    ))
                }),
            ),
            (
                "__accept",
                on(|this, target, args, _| {
                    let session = this.session(&*this.connect()?, target)?;
                    if let Some(seen) = lock(&this.seen).get_mut(&session) {
                        seen.answer = Some(Answer::Accept(word(args, 0).to_owned()));
                    }
                    Ok((Json::Null, None))
                }),
            ),
            (
                "__front",
                on(|this, target, _, _| {
                    let params = json!({ "targetId": target });
                    this.connect()?
                        .call(None, "Target.activateTarget", params, COMMAND)?;
                    Ok((Json::Null, None))
                }),
            ),
            (
                "__wait",
                on(|this, target, args, cancel| {
                    let ms = args.get(1).and_then(Json::as_u64).unwrap_or(10_000);
                    let until = Until::Says(word(args, 0).to_owned());
                    this.wait(target, &until, Duration::from_millis(ms), cancel)?;
                    Ok((Json::Null, None))
                }),
            ),
        ];
        let stop = cancel.clone();
        let ran = harness_script::run(
            PRELUDE,
            body,
            &functions,
            Instant::now() + SCRIPT,
            move || stop.is_requested(),
        );
        drop(functions);
        let used = used.take();
        touched.extend(used.iter().map(|u| u.target.clone()));
        touched.sort();
        touched.dedup();
        let happened = self.happened(who, &tabs, &used);
        let printed = ran.printed.join("\n");
        let said = match ran.value {
            Ok(value) if printed.is_empty() => Ok(shown(&value)),
            Ok(Json::Null) => Ok(printed),
            Ok(value) => Ok(format!("{printed}\n\nReturned: {}", shown(&value))),
            Err(e) if printed.is_empty() => Err(e),
            Err(e) => Err(format!("{printed}\n\n{e}")),
        };
        reported(said, &happened)
    }

    pub(crate) fn page(
        &self,
        who: Who,
        input: &Json,
        touched: &mut Vec<String>,
    ) -> Result<String, String> {
        let used = self.begin(who, input["tab"].as_str().unwrap_or_default(), None)?;
        touched.push(used.target.clone());
        let tabs = self.targets_of(who);
        let body = input["script"].as_str().unwrap_or_default();
        let value = self.evaluate(&used.target, &format!("(async () => {{\n{body}\n}})()"));
        reported(
            value.map(|v| shown(&v)),
            &self.happened(who, &tabs, &[used]),
        )
    }

    /// What happened in the tabs a call `used`, having had `tabs` when it
    /// began.
    fn happened(&self, who: Who, tabs: &[String], used: &[Used]) -> String {
        // What a script's own click sets off starts just after it.
        thread::sleep(QUIET);
        let mut reports = Vec::new();
        for tab in used {
            let report = self.end(tab, QUIET, false);
            if !report.said.is_empty() {
                let lines = [report.said, report.more].concat();
                reports.push(format!(
                    "What happened in `{}`:\n- {}",
                    tab.name,
                    lines.join("\n- ")
                ));
            }
        }
        reports.extend((self.opened(who, tabs).iter()).map(|tab| format!("Opened the tab {tab}")));
        reports.join("\n\n")
    }
}

/// What a call says, then what `happened` in its tabs, whether it failed
/// or not.
fn reported(said: Result<String, String>, happened: &str) -> Result<String, String> {
    let with = |said: String| match happened {
        "" => said,
        happened => format!("{said}\n\n{happened}"),
    };
    said.map(with).map_err(with)
}
