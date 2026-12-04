// مساعدات زمن التشغيل الحرّة (E1: نُقلت من runtime.rs بلا تغيير سلوك).

use super::*;

/// معاينة محدودة لنصّ بلا كسر محرف.
pub(super) fn bounded_preview(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        format!("{}…", text.chars().take(max).collect::<String>())
    }
}

/// حجج الأداة كما يعرضها سطر الفعل في المحادثة: الحقول التي يقرأ بها المستخدم ما فُعل (المسار، الرابط، الأمر…) أولًا
/// وحدها، كل منها سطره الأول. قِيس 2026-10-06: الحجج كاملةً مرتّبةً أبجديًّا قُصّت عند 200 حرف داخل «content» قبل
/// «path»، فظهر «كتب ملفًّا» بلا اسم الملف. حجج بلا حقل منها تُختصر كما كانت.
pub(super) fn action_preview(args: &serde_json::Value) -> String {
    const SALIENT: [&str; 9] = ["path", "url", "command", "file_name", "title", "query", "name", "script", "code"];
    if let Some(map) = args.as_object() {
        let mut picked = serde_json::Map::new();
        for key in SALIENT {
            if let Some(text) = map.get(key).and_then(serde_json::Value::as_str) {
                let first = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
                if !first.is_empty() {
                    picked.insert(key.to_string(), serde_json::Value::String(bounded_preview(first, 160)));
                }
            }
        }
        if !picked.is_empty() {
            return serde_json::Value::Object(picked).to_string();
        }
    }
    bounded_preview(&args.to_string(), 200)
}

#[cfg(test)]
mod action_preview_tests {
    use super::action_preview;

    #[test]
    fn the_path_survives_a_long_content_argument() {
        let args = serde_json::json!({ "content": "x".repeat(5_000), "path": "outputs/dashboard.html" });
        let shown = action_preview(&args);
        let parsed: serde_json::Value = serde_json::from_str(&shown).unwrap();
        assert_eq!(parsed["path"], "outputs/dashboard.html");
        assert!(shown.len() < 300, "the content leaked into the action line");
    }

    #[test]
    fn a_multi_line_command_keeps_its_first_line_and_unknown_shapes_fall_back() {
        let shown = action_preview(&serde_json::json!({ "command": "
  Get-ChildItem outputs
exit 0" }));
        assert!(shown.contains("Get-ChildItem outputs") && !shown.contains("exit 0"));
        assert_eq!(action_preview(&serde_json::json!({ "n": 3 })), "{\"n\":3}");
    }
}

/// أقصى طول للردّ المحفوظ في `result_summary` (حدّ العمود).
pub(super) const ANSWER_LIMIT: usize = 4000;

pub(super) fn bounded_answer(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if text.chars().count() <= ANSWER_LIMIT {
        return Some(text.to_string());
    }
    let mut cut: String = text.chars().take(ANSWER_LIMIT - 1).collect();
    cut.push('…');
    Some(cut)
}

/// الأدلّة الموثوقة مقسومة بموقفها من الادّعاء.
#[derive(Default)]
pub(super) struct TrustedSplit {
    pub(super) supports: Vec<String>,
    pub(super) counters: Vec<String>,
    /// ملاحظات مقيسة (Phase-05): معرّف الدليل ونصّ ما لوحظ. تؤيّد ادّعاءً مهيكلًا
    /// واحدًا حين تظهر قيمته فيها، ولا تؤيّد غيره.
    pub(super) observed: Vec<(String, String)>,
}

/// أقصى عدد أسطر في قائمة «ما أُنجز».
pub(super) const MAX_DONE_ACTIONS: usize = 20;

/// أداة يُعدّ نجاحها إنجازًا لا يُعاد: كل ما ليس قراءة أو سردًا أو ملاحظة صفحة أو شاشة.
pub(super) fn is_effectful(tool_id: &str) -> bool {
    const READS: [&str; 7] = [
        "polaris.workspace.list",
        "polaris.workspace.read",
        "polaris.tool.context.read",
        "polaris.browser.read",
        "polaris.browser.screenshot",
        "polaris.browser.history",
        "polaris.browser.tabs",
    ];
    !READS.contains(&tool_id)
}

/// سبب الفشل أو الحجب كما يُحفظ مع المهمّة: رمز ثابت وتفصيل قصير بلا محتوى خام.
pub(super) fn failure_text(stop: &StopReason) -> String {
    let detail = match stop {
        StopReason::ModelOutputInvalid(d)
        | StopReason::NoModelRouted(d)
        | StopReason::GraphInvalid(d)
        | StopReason::ProviderUnavailable(d)
        | StopReason::ProviderCreditExhausted(d)
        | StopReason::DeliverablesIncomplete(d)
        | StopReason::TasksBlocked(d)
        | StopReason::TasksFailed(d)
        | StopReason::RepeatedDenials(d)
        | StopReason::TamperDetected(d)
        | StopReason::StorageFailure(d) => d.clone(),
        StopReason::BudgetExhausted(b) => format!("{b:?}"),
        _ => String::new(),
    };
    let text = if detail.is_empty() { stop_code(stop).to_string() } else { format!("{}: {detail}", stop_code(stop)) };
    // حدّ عقد العرض (MissionDetailV1.failure_reason ≤ 256): سبب أطول يُسقط قائمة المهامّ كلها عند التحقّق
    // (قِيس في انحدار Phase-03 بعد أن صار سبب المخرجات المشوّهة يحمل مقتطفًا).
    text.chars().take(FAILURE_REASON_MAX_CHARS).collect()
}

/// رمز ثابت لسبب التوقّف، يدخل الحاجز دون تفصيل داخلي.
pub(super) fn stop_code(stop: &StopReason) -> &'static str {
    match stop {
        StopReason::NoProgress => "NO_PROGRESS",
        StopReason::BudgetExhausted(_) => "BUDGET_EXHAUSTED",
        StopReason::ModelOutputInvalid(_) => "MODEL_OUTPUT_INVALID",
        StopReason::NoModelRouted(_) => "NO_MODEL_ROUTED",
        StopReason::GraphInvalid(_) => "TASK_GRAPH_INVALID",
        StopReason::Cancelled => "MISSION_CANCELLED",
        StopReason::DeadlineExceeded => "DEADLINE_EXCEEDED",
        StopReason::ProviderUnavailable(_) => "PROVIDER_UNAVAILABLE",
        StopReason::ProviderCreditExhausted(_) => "PROVIDER_CREDIT_EXHAUSTED",
        StopReason::DeliverablesIncomplete(_) => "DELIVERABLES_INCOMPLETE",
        StopReason::TasksBlocked(_) => "TASKS_BLOCKED",
        StopReason::TasksFailed(_) => "TASKS_FAILED",
        StopReason::RepeatedDenials(_) => "REPEATED_DENIALS",
        StopReason::TamperDetected(_) => "TAMPER_DETECTED",
        StopReason::StorageFailure(_) => "STORAGE_FAILURE",
    }
}

/// قاعدة التحقق بحسب نوع الادّعاء. ادّعاء الإنجاز يحتاج أثر اختبار حقيقيًّا.
pub(super) fn rule_for(claim_type: ClaimType) -> VerificationRule {
    match claim_type {
        ClaimType::Completion => VerificationRule::requires_tests("p03.rule.completion"),
        _ => VerificationRule::strict_fact("p03.rule.fact"),
    }
}
