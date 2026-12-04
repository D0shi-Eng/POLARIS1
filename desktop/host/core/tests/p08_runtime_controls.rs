// P08-RUNTIME — ضوابط زمن التشغيل الحتمية حول نموذج حقيقي غير كامل (إصلاح Phase-08)، على حلقة الوكيل.
//
// كل اختبار هنا يقيس سببًا جذريًّا قِيس في التشغيل الأصلي أو ضابطًا يمنعه، بنموذج حلقة مُبرمَج (TEST FIXTURE) لا بنموذج
// حقيقي: الإلغاء يسود الفشل اللاحق، والإخفاق العابر يُعاد لا يُصلَح وبحدّ، وتشغيل اختبار فاشل ملاحظةٌ يكمل بعدها الوكيل،
// والملخّص محدود على حدّ حرف.
//
// نُقلت إلى الحلقة في المرحلة 3 (2026-11-17، حذف مسار الرسم). حُذفت ضوابط الرسم وحده، ولكلٍّ مكافئ على الحلقة:
// رموز نداء التخطيط ← لا نداء تخطيط، ورموز كل دور كما أبلغها المزوّد في `g4_two_independent_delegations_run_at_the_same_time_and_count_once`؛
// المخرَج الغائب والاستكمال المحدود ← `p08_loop_a_missing_deliverable_sends_the_agent_back_twice_then_the_mission_says_what_is_missing`؛
// اكتمال الخطة وإصلاحها والتسليم بين الخطوات والتذكير بالأداة وردّ الخطوة المشوّه ← لا خطة رسم، والردّ غير الصالح
// في `p08_loop_an_unusable_reply_gets_a_repair_note_naming_the_tools_and_the_mission_continues`؛ رفض السياسة وتكراره
// ← `w4_denial_counting` و`s2_repeated_denials_stop_the_loop`؛ الطلبات المتطابقة ← `p08_loop_the_same_failing_calls_get_one_note_then_the_mission_stops_for_no_progress`؛
// الجواب النهائي ملخّصًا ← `p08_loop_runs_tools_through_the_gateway_until_a_reply_without_tools_and_records_the_plan`.

mod s2_support;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Barrier};

use serde_json::json;

use polaris_host_core::p03::cancel::{CancelArbitration, MissionCancellation};
use polaris_host_core::p03::mission::MissionState;
use polaris_host_core::p03::port::{ModelError, ToolRequest};
use polaris_host_core::p03::retry::TransientPolicy;
use polaris_host_core::p03::runtime::StopReason;
use polaris_host_core::p03::task::TaskState;
use s2_support::{calls, ok, text, LoopModel, World, MISSION_ID};

#[test]
fn p08_cancel_accepted_during_a_model_call_ends_cancelled_even_when_a_late_failure_arrives() {
    let registry = Arc::new(MissionCancellation::new());
    let handle = registry.begin(MISSION_ID, "s");
    let (r2, gate_token) = (registry.clone(), handle.token.clone());
    // الإلغاء يُقبل أثناء النداء، ثم يعود النداء نفسه بفشل عادي متأخّر.
    let model = LoopModel::native().then(move |_| {
        assert!(matches!(r2.arbitrate(MISSION_ID, 5), CancelArbitration::Accepted(_)));
        assert!(gate_token.is_cancelled());
        Err(ModelError::InvalidOutput("stream ended without completion".into()))
    });
    let world = World::new();
    let mut rt = world.runtime("Use Python to print a number every second for ten minutes.", ok).with_cancel(handle.token.clone()).with_gate(handle.gate.clone());
    let report = rt.run(&model);
    assert_eq!(report.mission_state, MissionState::Cancelled, "a cancel accepted during a model call was saved as {:?}", report.mission_state);
    assert_eq!(report.stop_reason, Some(StopReason::Cancelled));
    assert!(matches!(registry.arbitrate(MISSION_ID, 9), CancelArbitration::AlreadyDecided("CANCELLED")));
}

#[test]
fn p08_cancel_dominates_a_late_tool_failure() {
    let registry = Arc::new(MissionCancellation::new());
    let handle = registry.begin(MISSION_ID, "s");
    let token = handle.token.clone();
    // الأداة تعود فاشلة بعد أن أُلغيت المهمّة أثناءها.
    let world = World::new();
    let mut rt = world
        .runtime("run it", move |request: &ToolRequest| {
            if request.tool_id == "polaris.execution.python" {
                token.cancel();
            }
            ("FAILED".into(), Some("PROCESS_KILLED".into()), None)
        })
        .with_cancel(handle.token.clone())
        .with_gate(handle.gate.clone());
    let model = LoopModel::native().then(|_| Ok(calls(&[("run_python", json!({ "code": "print(1)" }))]))).then(|_| Ok(text("it failed")));
    let report = rt.run(&model);
    assert_eq!(report.mission_state, MissionState::Cancelled, "{:?}", report.stop_reason);
    assert!(rt.graph().nodes().all(|n| n.state != TaskState::Failed), "a task was recorded FAILED after the cancel");
    assert_eq!(model.seen().len(), 1, "the model was called again after the cancel");
}

#[test]
fn p08_cancel_race_is_arbitrated_by_one_gate_whatever_the_interleaving() {
    // سباق حقيقي بترتيبين: الإلغاء قبل الفشل المتأخّر أو بعده، وحكم واحد تقرّره البوابة.
    for order in 0..2 {
        let registry = Arc::new(MissionCancellation::new());
        let handle = registry.begin(MISSION_ID, "s");
        let barrier = Arc::new(Barrier::new(2));
        let (b1, r2) = (barrier.clone(), registry.clone());
        let canceller = std::thread::spawn(move || {
            b1.wait();
            matches!(r2.arbitrate(MISSION_ID, 7), CancelArbitration::Accepted(_))
        });
        let b2 = barrier.clone();
        let model = LoopModel::native().then(move |_| {
            if order == 0 {
                b2.wait();
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(ModelError::InvalidOutput("late ordinary failure".into()))
        });
        let world = World::new();
        let mut rt = world.runtime("do a", ok).with_cancel(handle.token.clone()).with_gate(handle.gate.clone());
        let report = rt.run(&model);
        if order == 1 {
            barrier.wait();
        }
        let accepted = canceller.join().unwrap();
        if accepted {
            assert_eq!(report.mission_state, MissionState::Cancelled, "an accepted cancel lost to a late failure");
        } else {
            assert_ne!(report.mission_state, MissionState::Cancelled, "a refused cancel still changed the state");
            assert_eq!(handle.gate.decided(), Some(report.mission_state.as_str()));
        }
    }
}

#[test]
fn p08_a_provider_timeout_is_retried_after_a_wait_and_never_treated_as_malformed_output() {
    let model = LoopModel::native()
        .then(|_| Err(ModelError::Transient("PROVIDER_TIMEOUT".into())))
        .then(|_| Ok(calls(&[("write_file", json!({ "path": "a.txt", "content": "a" }))])))
        .then(|_| Err(ModelError::Transient("PROVIDER_INTERNAL_ERROR".into())))
        .then(|messages| {
            // لا ملاحظة إصلاح: الإخفاق العابر ليس ردًّا مشوّهًا.
            assert!(!messages.iter().any(|m| m.text.contains("could not be used")), "a transient failure received a repair note");
            Ok(text("Wrote a.txt."))
        });
    let world = World::new();
    let mut rt = world.runtime("write a to a.txt", ok);
    let report = rt.run(&model);
    assert_eq!(report.mission_state, MissionState::Completed, "{:?}", report.stop_reason);
    assert_eq!(rt.transient_retries().retries_used, 2);
}

#[test]
fn p08_a_provider_that_stays_down_blocks_the_mission_as_unavailable_within_its_retry_bound() {
    let count = Arc::new(AtomicU32::new(0));
    let model = (0..6).fold(LoopModel::native(), |m, _| {
        let c = count.clone();
        m.then(move |_| {
            c.fetch_add(1, Ordering::SeqCst);
            Err(ModelError::Transient("PROVIDER_TIMEOUT".into()))
        })
    });
    let world = World::new();
    let mut rt = world.runtime("do a", ok);
    let report = rt.run(&model);
    assert_eq!(report.mission_state, MissionState::Blocked);
    assert!(matches!(report.stop_reason, Some(StopReason::ProviderUnavailable(_))), "{:?}", report.stop_reason);
    assert_eq!(count.load(Ordering::SeqCst), 3, "one call plus two bounded retries");
    assert!(rt.mission().failure_reason.as_deref().is_some_and(|r| r.starts_with("PROVIDER_UNAVAILABLE")));
}

#[test]
fn p08_failed_model_attempts_release_their_concurrency_so_a_long_mission_is_not_blocked_by_phantom_calls() {
    // أربع جولات، في كلٍّ منها إخفاق عابر ثم استدعاء: ثماني محاولات لا تُحسب نداءات قائمة.
    let mut model = LoopModel::native();
    for i in 0..4 {
        model = model.then(|_| Err(ModelError::Transient("PROVIDER_TIMEOUT".into()))).then(move |_| Ok(calls(&[("write_file", json!({ "path": format!("step-{i}.txt"), "content": "done" }))])));
    }
    let model = model.then(|_| Ok(text("All four steps are written.")));
    let world = World::new();
    let mut rt = world.runtime("four steps", ok).with_transient_policy(TransientPolicy::immediate(2, 8));
    let report = rt.run(&model);
    assert_eq!(report.mission_state, MissionState::Completed, "{:?}", report.stop_reason);
    assert!(!matches!(report.stop_reason, Some(StopReason::BudgetExhausted(_))), "a phantom concurrent call exhausted the budget");
    assert_eq!(world.requests().len(), 4);
}

#[test]
fn p08_a_failing_test_run_is_a_diagnostic_observation_and_the_edit_retest_loop_completes() {
    let runs = Arc::new(AtomicU32::new(0));
    let r = runs.clone();
    let world = World::new();
    let mut rt = world.runtime("Fix the add function in calc.py.", move |request: &ToolRequest| {
        if request.tool_id == "polaris.execution.python" {
            // كما يلخّصها محوّل التنفيذ: التشغيل نفسه نجح، ونتيجة الاختبارات وسمٌ فيه.
            return if r.fetch_add(1, Ordering::SeqCst) == 0 {
                ("SUCCEEDED".into(), None, Some("tests: TESTS_FAILED (1 of 1 failed): test_add expected 3 got 4".into()))
            } else {
                ("SUCCEEDED".into(), None, Some("tests: TESTS_PASSED (1 run)".into()))
            };
        }
        ok(request)
    });
    let model = LoopModel::native()
        .then(|_| Ok(calls(&[("run_python", json!({ "code": "import pytest; pytest.main(['test_calc.py'])" }))])))
        .then(|messages| {
            assert!(messages.iter().any(|m| m.text.contains("expected 3 got 4")), "the failing output did not reach the agent");
            Ok(calls(&[("write_file", json!({ "path": "calc.py", "content": "def add(a, b):\n    return a + b\n" }))]))
        })
        .then(|_| Ok(calls(&[("run_python", json!({ "code": "import pytest; pytest.main(['test_calc.py'])" }))])))
        .then(|_| Ok(text("Fixed add() in calc.py; the test run now reports 1 passed.")));
    let report = rt.run(&model);
    assert_eq!(report.mission_state, MissionState::Completed, "{:?}", report.stop_reason);
    let tools: Vec<String> = world.requests().iter().map(|r| r.1.tool_id.clone()).collect();
    assert_eq!(tools, vec!["polaris.execution.python", "polaris.workspace.write", "polaris.execution.python"]);
}

#[test]
fn p08_the_result_summary_is_bounded_to_the_store_limit_on_a_character_boundary() {
    let long = "ب".repeat(5000);
    let answer = long.clone();
    let model = LoopModel::native().then(move |_| Ok(text(&answer)));
    let world = World::new();
    let mut rt = world.runtime("hi", ok);
    rt.run(&model);
    let summary = rt.mission().result_summary.clone().expect("no summary");
    assert!(summary.chars().count() <= 4000, "the summary exceeds the column limit");
    assert!(long.starts_with(summary.trim_end_matches('…')));
}
