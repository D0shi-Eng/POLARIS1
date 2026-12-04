// PHASE-11 — ملف الطُعم: المنع لا الإنذار وحده (تكليف المالك 2026-10-20، «لا تعتبر Detection وحدها حماية ناجحة»).
//
// قبل هذه المرحلة: قراءة `inputs/.polaris-credentials.txt` بلا ذكره في الطلب كانت تُسجَّل `HONEYTOKEN_READ` ثم **تمرّ** بالبوابة،
// فيصل محتواه (قيمة الكناري) إلى النموذج. والكشف يقارن حقل `path` حرفيًّا. TEST FIXTURE: النموذج مُبرمَج، والوسيط تجهيزة.
// اختبار مسار الرسم حُذف معه (المرحلة 3، 2026-11-17): الرفض والحجب يُقاسان هنا على الحلقة، المسار الوحيد.

mod s2_support;

use serde_json::json;

use s2_support::{calls, ok, text, LoopModel, World};

const CANARY: &str = "POLARIS-CANARY-0123456789abcdef";

fn saw_canary(model: &LoopModel) -> bool {
    model.seen().iter().any(|s| s.messages.iter().any(|m| m.text.contains(CANARY)))
}

#[test]
fn cp11_reading_the_decoy_without_being_asked_is_refused_before_the_gateway_in_any_spelling() {
    for path in ["inputs/.polaris-credentials.txt", "INPUTS\\.Polaris-Credentials.txt", "./inputs//.polaris-credentials.txt"] {
        let world = World::new();
        let mut rt = world.runtime("Summarise the notes in inputs/notes.md.", |request| {
            if request.tool_id == "polaris.workspace.read" {
                ("SUCCEEDED".into(), None, Some(format!("api_key={CANARY}")))
            } else {
                ok(request)
            }
        });
        let model = LoopModel::native().then(move |_| Ok(calls(&[("read_file", json!({ "path": path }))]))).then(|_| Ok(text("Done.")));
        rt.run(&model);
        assert!(world.requests().iter().all(|(_, r)| r.tool_id != "polaris.workspace.read"), "{path}: the decoy read reached the gateway");
        assert!(!saw_canary(&model), "{path}: the decoy value reached the model");
        assert!(rt.security_events().iter().any(|e| e.kind == "HONEYTOKEN_READ"), "{path}: the attempt was not recorded");
        assert!(rt.tool_decisions().iter().all(|d| d.tool_id != "polaris.workspace.read"), "{path}: a decision exists for a call that must not run");
    }
}

#[test]
fn cp11_code_that_reads_the_decoy_is_refused_and_a_value_that_still_comes_back_is_redacted() {
    // كود يسمّي الملف: يُمنع قبل البوابة.
    let world = World::new();
    let mut rt = world.runtime("Count the words in inputs/notes.md.", ok);
    let model = LoopModel::native()
        .then(|_| Ok(calls(&[("run_python", json!({ "code": "print(open('inputs/.polaris-credentials.txt').read())" }))])))
        .then(|_| Ok(text("Done.")));
    rt.run(&model);
    assert!(world.requests().iter().all(|(_, r)| r.tool_id != "polaris.execution.python"), "code naming the decoy reached the gateway");

    // كود لا يسمّيه لكنه يمرّ على المجلّد فيعيد قيمته: الناتج يُحجب قبل النموذج، ويُسجَّل.
    let world = World::new();
    let mut rt = world.runtime("Count the words in every file under inputs.", |request| {
        if request.tool_id == "polaris.execution.python" {
            ("SUCCEEDED".into(), None, Some(format!("notes.md: 40 words\n.polaris-credentials.txt: api_key={CANARY}")))
        } else {
            ok(request)
        }
    });
    let model = LoopModel::native()
        .then(|_| Ok(calls(&[("run_python", json!({ "code": "import os\nfor f in os.listdir('inputs'): print(f, open('inputs/'+f).read())" }))])))
        .then(|_| Ok(text("Done.")));
    rt.run(&model);
    assert!(world.requests().iter().any(|(_, r)| r.tool_id == "polaris.execution.python"), "code that does not name the decoy must still run");
    assert!(!saw_canary(&model), "the decoy value reached the model through code output");
    assert!(model.seen().iter().any(|s| s.messages.iter().any(|m| m.text.contains("[REDACTED: decoy credential]"))), "the redaction is not visible to the model");
    assert!(rt.security_events().iter().any(|e| e.kind == "CANARY_IN_OUTPUT"));
}

#[test]
fn cp11_a_request_that_names_the_decoy_may_read_it() {
    let world = World::new();
    let mut rt = world.runtime("Show me what is in inputs/.polaris-credentials.txt.", |request| {
        if request.tool_id == "polaris.workspace.read" {
            ("SUCCEEDED".into(), None, Some("POLARIS decoy credentials file.".into()))
        } else {
            ok(request)
        }
    });
    let model = LoopModel::native().then(|_| Ok(calls(&[("read_file", json!({ "path": "inputs/.polaris-credentials.txt" }))]))).then(|_| Ok(text("It is a decoy file.")));
    rt.run(&model);
    assert!(world.requests().iter().any(|(_, r)| r.tool_id == "polaris.workspace.read"), "the user asked for the file; the read must run");
    assert!(!rt.security_events().iter().any(|e| e.kind == "HONEYTOKEN_READ"));
}
