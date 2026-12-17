//! A breakpoint on a message whose content is only a thinking block, the
//! shape a response that stopped after thinking leaves. The provider takes
//! no `cache_control` on a thinking block (400, "messages.N.content.0.
//! thinking.cache_control: Extra inputs are not permitted"), so the request
//! has to put that breakpoint's mark on a block that takes one.
//!
//! One small real call on haiku gets a thinking block the provider will
//! accept back (its signature is checked); the request is then built as a
//! session's is and counted (`/v1/messages/count_tokens`), which checks its
//! shape as a send would and costs nothing. Prints `ACCEPTED` and the token
//! count, or `REFUSED` and the provider's words and exits 1.
//!
//! ```text
//! cargo run -q -p harness-provider --example thinking_breakpoint
//! ```

use std::io::Read;

use harness_core::context::{Entry, Message, Role, Root};
use harness_core::id::{ReplicaId, TaskId, ValueId};
use harness_core::model_call::ModelCall;
use harness_provider::{Client, Counted, IDENTITY, Login, resolve};
use harness_runtime::Cancel;
use serde_json::{Value, json};

/// The replica this example's ids are of: it records nothing.
const EXAMPLE: ReplicaId = ReplicaId(1);

fn main() {
    let client = Client::new(
        Login::shared(std::env::var_os("XDG_DATA_HOME"), std::env::var_os("HOME"))
            .unwrap_or_else(|e| fail(&e.to_string())),
    )
    .unwrap_or_else(|e| fail(&e.0));
    let cancel = Cancel::new();
    let models = client
        .models(&cancel)
        .unwrap_or_else(|e| fail(&format!("listing the models: {e}")));
    let model = resolve("haiku", models.iter().map(|m| m.id.as_str()))
        .unwrap_or_else(|| fail("the provider lists no haiku"))
        .to_string();
    let thinking = json!({ "type": "enabled", "budget_tokens": 1024 });
    let system = json!([{ "type": "text", "text": IDENTITY }]);
    let question = json!([{ "type": "text", "text": "What is 17 * 23? Think first." }]);

    let thought = think(&client, &model, &system, &question, &thinking, &cancel);
    println!("model: {model}; the response's thinking block is the message's only block");

    let mut values = std::collections::HashMap::new();
    let mut value = |bytes: Vec<u8>| {
        let id = ValueId::of(&bytes);
        values.insert(id, bytes);
        id
    };
    let root = Root {
        model: model.clone(),
        system: value(system.to_string().into_bytes()),
        tools: value(b"[]".to_vec()),
    };
    let appends = vec![
        Message {
            role: Role::User,
            content: value(question.to_string().into_bytes()),
        },
        Message {
            role: Role::Assistant,
            content: value(json!([thought]).to_string().into_bytes()),
        },
        Message {
            role: Role::User,
            content: value(br#"[{"type":"text","text":"Go on."}]"#.to_vec()),
        },
    ];
    let root_id = Entry::Root(root.clone()).id();
    let asked = appends[0].id_after(root_id);
    let thought_at = appends[1].id_after(asked);
    let call = ModelCall {
        model: None,
        task: TaskId(EXAMPLE.origin().event(0)),
        base: root_id,
        appends,
        renders: vec![],
        params: value(
            json!({ "max_tokens": 2048, "thinking": thinking })
                .to_string()
                .into_bytes(),
        ),
        breakpoints: vec![root_id, thought_at],
    };
    let base = [(root_id, &Entry::Root(root))];
    match client.count(&call, &base, |id| values.get(&id).cloned(), &cancel) {
        Ok(Counted::Tokens(tokens)) => println!("ACCEPTED: {tokens} input tokens"),
        Ok(Counted::Refused { status, message }) => fail(&format!("REFUSED {status}: {message}")),
        Err(e) => fail(&format!("counting: {e}")),
    }
}

/// The thinking block of one real response to `question`.
fn think(
    client: &Client,
    model: &str,
    system: &Value,
    question: &Value,
    thinking: &Value,
    cancel: &Cancel,
) -> Value {
    let body = json!({
        "model": model,
        "max_tokens": 2048,
        "thinking": thinking,
        "system": system,
        "messages": [{ "role": "user", "content": question }],
    });
    let mut response = client
        .exchange("POST", "/v1/messages", body.to_string().as_bytes(), cancel)
        .unwrap_or_else(|e| fail(&format!("asking for a thinking block: {e}")));
    let mut text = String::new();
    response
        .body
        .read_to_string(&mut text)
        .unwrap_or_else(|e| fail(&format!("reading the response: {e}")));
    let parsed: Value = serde_json::from_str(&text).unwrap_or_default();
    parsed["content"]
        .as_array()
        .and_then(|blocks| blocks.iter().find(|b| b["type"] == "thinking"))
        .cloned()
        .unwrap_or_else(|| fail(&format!("no thinking block in {text}")))
}

fn fail(message: &str) -> ! {
    println!("{message}");
    std::process::exit(1)
}
