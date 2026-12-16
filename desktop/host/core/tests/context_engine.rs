// محرّك السياق ومحرّك ترشيد الرموز عبر المضيف الحقيقي (2026-12-16).
//
// النموذج تجهيزة على الحلقة المحلية (TEST FIXTURE) تجيب بنداءات أصيلة كما يجيب نموذج حقيقي؛ البوابة والأدوات وسجلّ الجلسة
// وعمليات IPC حقيقية. ما يُقاس:
//   ١ — ناتج أداة مكرّر يصل النموذجَ مرّة واحدة في الطلب الفعلي، ويظهر توفيره في `usage.efficiency`.
//   ٢ — `conversation.context` يقيس السياق مقابل نافذة النموذج المعلنة، و`conversation.compact` يطويه، والدور التالي يبدأ من
//       الملخّص المهيكل وفيه طلبات المستخدم بنصّها، و`conversation.restore` يعيد الأصل.
//   ٣ — الضغط يُرفض أثناء انتظار قرار، ونقطة استعادة مجهولة تُرفض بلا أثر.

mod p08_support;

use p08_support::build;
use p08_support::loop_fx::{call, loop_calls, loop_model, say};
use p08_support::support::{MockServer, Recorded};
use serde_json::{json, Value};

const NOTES: &str = "POLARIS context engine fixture line: totals stay in outputs/totals.csv and are never rounded.\n";

/// موضع آخر علامة دور في الطلب، وعدد نتائج الأدوات بعدها: موضع الوكيل في الدور الحالي.
fn turn_of(body: &str) -> (&'static str, usize) {
    let marks = ["[[T1]]", "[[T2]]", "[[T3]]", "[[NET]]"];
    let (mark, at) = marks.iter().filter_map(|m| body.rfind(m).map(|i| (*m, i))).max_by_key(|(_, i)| *i).unwrap_or(("", 0));
    (mark, body[at..].matches("\"role\":\"tool\"").count())
}

fn model() -> MockServer {
    loop_model(|r: &Recorded, _| match turn_of(&r.body) {
        ("[[T1]]", 0) => call("write_file", json!({ "path": "notes.md", "content": NOTES.repeat(30) })),
        ("[[T1]]", 1) => call("read_file", json!({ "path": "notes.md" })),
        ("[[T1]]", 2) => call("read_file", json!({ "path": "notes.md" })),
        ("[[T1]]", _) => say("notes.md holds the rule: totals stay in outputs/totals.csv."),
        ("[[T2]]", 0) => call("read_file", json!({ "path": "notes.md" })),
        ("[[T2]]", _) => say("Read again; the rule is unchanged."),
        ("[[T3]]", _) => say("Continuing from the checkpoint."),
        ("[[NET]]", 0) => call("run_python", json!({ "code": "import urllib.request\nprint(urllib.request.urlopen('http://example.com').status)\n", "network": true })),
        _ => say("ok"),
    })
}

fn user_texts(body: &Value) -> Vec<String> {
    body["messages"].as_array().into_iter().flatten().filter(|m| m["role"] == "user").filter_map(|m| m["content"].as_str().map(str::to_string)).collect()
}

#[test]
fn context_engine_dedup_measure_compact_continue_and_restore_through_the_host() {
    let h = build(Some(model()));
    let first = h.ok("mission.create", json!({ "title": "ctx", "objective": "[[T1]] Write notes.md, then read it to confirm. You must never round the totals.", "budget_preset": "EXTENDED" }))["mission_id"].as_str().unwrap().to_string();
    h.ok("conversation.begin", json!({ "mission_id": first }));
    assert_eq!(h.ok("mission.start", json!({ "mission_id": first }))["state"], "COMPLETED");

    // ١ — الطلب الذي قرأ فيه الوكيل الملف للمرة الثانية حمل الناتج الأول مختصرًا والثاني كاملًا.
    let calls = loop_calls(h.model.as_ref().unwrap());
    let after_second_read = calls.iter().find(|b| b["messages"].as_array().is_some_and(|m| m.iter().filter(|x| x["role"] == "tool").count() == 3)).expect("no request carried three tool results");
    let tools: Vec<String> = after_second_read["messages"].as_array().unwrap().iter().filter(|m| m["role"] == "tool").map(|m| m["content"].as_str().unwrap_or_default().to_string()).collect();
    assert!(tools[1].contains("identical output repeated in the result of"), "the first read was not shortened: {}", tools[1]);
    assert!(tools[2].matches("never rounded").count() >= 30, "the newest read must stay whole");

    let next = h.ok("conversation.continue", json!({ "mission_id": first, "message": "[[T2]] Read notes.md once more." }));
    let second = next["mission_id"].as_str().unwrap().to_string();
    assert_eq!(h.ok("mission.start", json!({ "mission_id": second }))["state"], "COMPLETED");

    // ٢ — القياس: نافذة النموذج معلنة (32768)، والحجم بأصنافه، وأكبر عنصر ناتج قراءة.
    let context = h.ok("conversation.context", json!({ "mission_id": second }))["context"].clone();
    assert_eq!(context["window_known"], true, "{context}");
    assert_eq!(context["usage"]["budget_source"], "MODEL_WINDOW");
    assert_eq!(context["usage"]["budget_tokens"], 32_768);
    assert_eq!(context["usage"]["largest"][0]["tool"], "read_file", "{context}");
    assert!(context["checkpoints"].as_array().unwrap().is_empty());
    let before_bytes = context["usage"]["bytes"].as_u64().unwrap();

    // تقرير الرموز: النداءات بلّغت رموزها (100 لكل نداء في التجهيزة)، والتوفير بالحذف مقيس لا مخترع.
    let efficiency = h.ok("usage.efficiency", json!({ "mission_id": second }));
    let report = &efficiency["efficiency"];
    assert_eq!(efficiency["turns"], 2);
    assert!(report["model_calls"].as_u64().unwrap() >= 6, "{report}");
    assert_eq!(report["reported_input_tokens"].as_u64().unwrap(), 100 * report["model_calls"].as_u64().unwrap());
    assert_eq!(report["unreported_calls"], 0);
    assert!(report["savings"]["deduplicated_tokens"].as_u64().unwrap() > 0, "{report}");
    assert_eq!(report["savings"]["method"], "MEASURED_SIZES_DIV_4");
    let read = report["tools"].as_array().unwrap().iter().find(|t| t["tool"] == "read_file").expect("read_file is reported");
    assert_eq!(read["calls"], 3);
    assert!(report["waste"].as_array().unwrap().iter().any(|w| w["kind"] == "REPEATED_TOOL_OUTPUT"), "{report}");

    // الضغط اليدوي: يُبقي الدور الأخير ويطوي الأول.
    let compaction = h.ok("conversation.compact", json!({ "mission_id": second, "keep_turns": 1 }))["compaction"].clone();
    assert!(compaction["after"]["bytes"].as_u64().unwrap() < before_bytes, "{compaction}");
    let checkpoint = compaction["checkpoint_seq"].as_i64().unwrap();
    let context = h.ok("conversation.context", json!({ "mission_id": second }))["context"].clone();
    assert_eq!(context["checkpoints"][0]["method"], "STRUCTURED");
    assert_eq!(context["checkpoints"][0]["trigger"], "MANUAL");
    assert_eq!(context["usage"]["active_summaries"], 1);

    // الدور التالي يبدأ من الملخّص: طلب المستخدم الأول بنصّه وقيده في أول رسالة، والملف الذي كُتب.
    let third = h.ok("conversation.continue", json!({ "mission_id": first, "message": "[[T3]] Continue." }))["mission_id"].as_str().unwrap().to_string();
    let seen = loop_calls(h.model.as_ref().unwrap()).len();
    assert_eq!(h.ok("mission.start", json!({ "mission_id": third }))["state"], "COMPLETED");
    let request = loop_calls(h.model.as_ref().unwrap())[seen].clone();
    let users = user_texts(&request);
    assert!(users[0].contains("POLARIS context checkpoint"), "{:?}", users.first());
    assert!(users[0].contains("You must never round the totals."), "the user's constraint was lost");
    assert!(users[0].contains("notes.md — write file"), "the changed file was lost");
    assert!(!request.to_string().contains("[[T1]] Write notes.md, then read it to confirm. You must never round the totals.\"},{\"role\":\"assistant\""), "the first turn was sent again in full");

    // الاستعادة: الملخّص يُلغى والأصل يعود.
    let restored = h.ok("conversation.restore", json!({ "mission_id": third, "checkpoint_seq": checkpoint }))["restore"].clone();
    assert_eq!(restored["revoked"], json!([checkpoint]));
    assert!(restored["after"]["bytes"].as_u64().unwrap() > restored["before"]["bytes"].as_u64().unwrap());
    let context = h.ok("conversation.context", json!({ "mission_id": third }))["context"].clone();
    assert_eq!(context["usage"]["active_summaries"], 0);
    assert_eq!(context["checkpoints"][0]["revoked"], true);

    // ٣ — نقطة ملغاة أو مجهولة تُرفض بلا أثر، وسلسلة السجلّ سليمة بعد كل ذلك.
    let refused = h.err("conversation.restore", json!({ "mission_id": third, "checkpoint_seq": checkpoint }));
    assert_ne!(refused["code"], "INTERNAL_ERROR");
    let p08 = h.host().phase08().unwrap();
    use polaris_host_core::p03::watch::session::{ChainCheck, SessionLog};
    assert!(matches!(p08.sessions.verify(&first), ChainCheck::Intact { .. }));
}

#[test]
fn context_engine_compaction_waits_while_a_turn_waits_for_a_decision() {
    let h = build(Some(model()));
    let id = h.ok("mission.create", json!({ "title": "net", "objective": "[[NET]] fetch example.com with Python" }))["mission_id"].as_str().unwrap().to_string();
    h.ok("conversation.begin", json!({ "mission_id": id }));
    assert_eq!(h.ok("mission.start", json!({ "mission_id": id }))["state"], "WAITING_FOR_APPROVAL");
    let refused = h.err("conversation.compact", json!({ "mission_id": id, "keep_turns": 0 }));
    assert_eq!(refused["code"], "CONFLICT", "{refused}");
    // القياس قراءة فقط ويعمل أثناء الانتظار.
    let context = h.ok("conversation.context", json!({ "mission_id": id }));
    assert!(context["context"]["usage"]["messages"].as_u64().unwrap() >= 2);
    // عقد الطلب يرفض ما خارج حدوده قبل أن يبلغ الخدمة.
    let invalid = h.err("conversation.compact", json!({ "mission_id": id, "keep_turns": 9 }));
    assert_ne!(invalid["code"], "INTERNAL_ERROR");
}
