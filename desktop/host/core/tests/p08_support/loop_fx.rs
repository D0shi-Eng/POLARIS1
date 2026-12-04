// تجهيزة نموذج حلقة الوكيل عبر المضيف الحقيقي (المرحلة 2، 2026-11-17). TEST FIXTURE: خادم على الحلقة المحلية يجيب
// بنداءات أدوات أصيلة أو بنصّ، بحسب عدد نتائج الأدوات في الطلب، كما يرى نموذج حقيقي محادثة واحدة. البوابة والأدوات حقيقية.

#![allow(dead_code)]

use std::time::Duration;

use serde_json::{json, Value};

use super::support::{handler, MockServer, Recorded, Reply};

/// ردّ مبثوث بصيغة OpenAI.
pub fn stream(parts: Vec<Value>) -> Reply {
    Reply::Stream { content_type: "text/event-stream", parts: parts.into_iter().map(|p| format!("data: {p}\n\n")).chain(std::iter::once("data: [DONE]\n\n".to_string())).collect(), gap: Duration::ZERO }
}

/// ردّ نصّي نهائي بلا أداة.
pub fn say(content: &str) -> Reply {
    stream(vec![
        json!({ "id": "c", "choices": [ { "delta": { "content": content } } ] }),
        json!({ "id": "c", "choices": [ { "delta": {}, "finish_reason": "stop" } ], "usage": { "prompt_tokens": 100, "completion_tokens": 20 } }),
    ])
}

/// نداء أداة أصيل واحد.
pub fn call(name: &str, args: Value) -> Reply {
    calls(&[(name, args)])
}

/// عدّة نداءات أصيلة في ردّ واحد.
pub fn calls(list: &[(&str, Value)]) -> Reply {
    let tool_calls: Vec<Value> = list
        .iter()
        .enumerate()
        .map(|(i, (name, args))| json!({ "index": i, "id": format!("call-{i}-{name}"), "type": "function", "function": { "name": name, "arguments": args.to_string() } }))
        .collect();
    stream(vec![
        json!({ "id": "c", "choices": [ { "delta": { "tool_calls": tool_calls } } ] }),
        json!({ "id": "c", "choices": [ { "delta": {}, "finish_reason": "tool_calls" } ], "usage": { "prompt_tokens": 100, "completion_tokens": 20 } }),
    ])
}

/// قائمة النماذج المحلية، كما يجيب LM Studio.
pub fn models(r: &Recorded) -> Option<Reply> {
    match r.path.as_str() {
        "/api/v0/models" => Some(Reply::Json(200, json!({ "data": [ { "id": "fixture-chat", "type": "llm", "arch": "fixture", "state": "loaded", "max_context_length": 32768 } ] }).to_string())),
        "/v1/models" => Some(Reply::Json(200, json!({ "data": [ { "id": "fixture-chat" } ] }).to_string())),
        _ => None,
    }
}

/// عدد نتائج الأدوات في طلب: موضع الوكيل في محادثته.
pub fn results(r: &Recorded) -> usize {
    r.body.matches("\"role\":\"tool\"").count()
}

/// هل الطلب نداء تسمية المحادثة (خارج الحلقة)؟
pub fn is_title_call(r: &Recorded) -> bool {
    r.body.contains("You name conversations")
}

/// نموذج حلقة: `turn` يأخذ الطلب وعدد نتائج الأدوات فيه. نداء التسمية يُجاب بعنوان ثابت.
pub fn loop_model(turn: impl Fn(&Recorded, usize) -> Reply + Send + Sync + 'static) -> MockServer {
    MockServer::start(handler(move |r: &Recorded| {
        if let Some(reply) = models(r) {
            return reply;
        }
        if !r.path.ends_with("/chat/completions") {
            return Reply::Json(404, "{}".into());
        }
        if is_title_call(r) {
            return say("Fixture title");
        }
        turn(r, results(r))
    }))
}

/// نداءات الحلقة المسجَّلة (بلا نداء التسمية)، بأجسامها مقروءة.
pub fn loop_calls(server: &MockServer) -> Vec<Value> {
    server.recorded().into_iter().filter(|r| r.path.ends_with("/chat/completions") && !is_title_call(r)).map(|r| serde_json::from_str(&r.body).unwrap_or(Value::Null)).collect()
}

/// محتوى رسائل الأدوات في طلب، مجموعًا.
pub fn tool_messages(body: &Value) -> String {
    body["messages"].as_array().map(|m| m.iter().filter(|x| x["role"] == "tool").filter_map(|x| x["content"].as_str()).collect::<Vec<_>>().join("\n")).unwrap_or_default()
}
