// تقرير كفاءة الرموز (محرّك ترشيد الرموز، 2026-12-16): الاستهلاك الفعلي والمقدَّر لكل نموذج ووكيل وأداة، والتوفير المحقّق،
// ومصادر الهدر، لمحادثة واحدة.
//
// كل رقم يحمل مصدره:
// - الفعلي: رموز بلّغها المزوّد في امتداد `chat` (PROVIDER_REPORTED).
// - المقدَّر: أحجام قاسها المضيف بالأحرف أو البايتات ÷ 4 (ESTIMATED، الطريقة نفسها التي يقدّر بها التوجيه). نداء لم يبلّغ رموزه يُعدّ
//   في `unreported_calls` ويُقدَّر من حجمه المقيس في سجلّ الدور، ولا يُجمع صفرًا مع الفعلي.
// - التوفير: ما لم يُرسل بقياس الحجم في كل نداء (أدوات مؤجَّلة، نواتج مكرّرة حُذفت، ضغط). لا نسبة تُخترع: تُحسب من هذه الأحجام وحدها.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;

use super::measure::{MEASURE_KEY, MODEL_TURN, TOOL_SELECTION};
use super::session::{SessionEvent, SessionKind};

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ModelUsage {
    pub model_id: String,
    pub calls: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// نداءات تمّت ولم يبلّغ مزوّدها رموزها.
    pub unreported_calls: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct AgentUsage {
    pub agent_id: String,
    pub calls: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ToolUsage {
    pub tool: String,
    pub calls: u64,
    pub failed: u64,
    /// حجم نواتجها في السجلّ بالبايتات، وتقديرها بالرموز.
    pub output_bytes: u64,
    pub estimated_tokens: u64,
}

/// تركيب الإدخال في آخر نداءات مقيسة: التعليمة، ومخططات الأدوات، والمحادثة (مقدَّر).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct InputComposition {
    pub turns_measured: u64,
    pub system_tokens: u64,
    pub tool_schema_tokens: u64,
    pub conversation_tokens: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Savings {
    /// رموز مخططات أدوات لم تُرسل لأنها مؤجَّلة، مجموعة على كل نداء (مقدَّر من الأحجام).
    pub deferred_tool_tokens: u64,
    /// رموز نواتج مكرّرة لم تُرسل، مجموعة على كل نداء.
    pub deduplicated_tokens: u64,
    /// رموز أزالها الضغط اليدوي المهيكل من المحادثة (الفرق قبل/بعد عند الضغط).
    pub compaction_tokens: u64,
    pub total_tokens: u64,
    pub method: &'static str,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WasteSource {
    pub kind: &'static str,
    pub detail: String,
    pub estimated_tokens: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct EfficiencyReport {
    pub model_calls: u64,
    pub reported_input_tokens: u64,
    pub reported_output_tokens: u64,
    pub unreported_calls: u64,
    /// تقدير إدخال النداءات التي لم تبلّغ رموزها، من حجمها المقيس.
    pub estimated_unreported_input_tokens: u64,
    pub models: Vec<ModelUsage>,
    pub agents: Vec<AgentUsage>,
    pub tools: Vec<ToolUsage>,
    pub composition: InputComposition,
    pub savings: Savings,
    pub waste: Vec<WasteSource>,
}

fn s<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str)
}

fn u(v: &Value, k: &str) -> u64 {
    v.get(k).and_then(Value::as_u64).unwrap_or(0)
}

fn tokens(chars_or_bytes: u64) -> u64 {
    chars_or_bytes.div_ceil(4)
}

fn measure_kind(e: &SessionEvent) -> Option<&str> {
    e.payload.get(MEASURE_KEY).and_then(Value::as_str)
}

/// يبني التقرير من امتدادات المحادثة (كما يعيدها `SqliteSpans::for_mission` لكل دور) وأحداث جلستها.
pub fn report(spans: &[Value], events: &[SessionEvent]) -> EfficiencyReport {
    let mut out = EfficiencyReport::default();
    let mut models: BTreeMap<String, ModelUsage> = BTreeMap::new();
    let mut agents: BTreeMap<String, AgentUsage> = BTreeMap::new();
    for span in spans.iter().filter(|s| s.get("name").and_then(Value::as_str) == Some("chat")) {
        let input = span.get("input_tokens").and_then(Value::as_u64);
        let output = span.get("output_tokens").and_then(Value::as_u64);
        let ok = s(span, "status") == Some("OK");
        let model = clip(s(span, "model_id").unwrap_or("unknown"), 200);
        let entry = models.entry(model.clone()).or_insert_with(|| ModelUsage { model_id: model, ..Default::default() });
        entry.calls += 1;
        entry.input_tokens += input.unwrap_or(0);
        entry.output_tokens += output.unwrap_or(0);
        let unreported = ok && (input.is_none() || output.is_none());
        entry.unreported_calls += u64::from(unreported);
        let agent = clip(s(span, "agent_id").unwrap_or("coordinator"), 200);
        let a = agents.entry(agent.clone()).or_insert_with(|| AgentUsage { agent_id: agent, ..Default::default() });
        a.calls += 1;
        a.input_tokens += input.unwrap_or(0);
        a.output_tokens += output.unwrap_or(0);
        out.model_calls += 1;
        out.reported_input_tokens += input.unwrap_or(0);
        out.reported_output_tokens += output.unwrap_or(0);
        out.unreported_calls += u64::from(unreported);
    }
    out.models = models.into_values().collect();
    // حدود العقد على طول القوائم: الأكبر استهلاكًا يبقى (بعد الترتيب).
    out.models.sort_by_key(|x| std::cmp::Reverse(x.input_tokens + x.output_tokens));
    out.agents = agents.into_values().collect();
    out.agents.sort_by_key(|x| std::cmp::Reverse(x.input_tokens + x.output_tokens));

    // الأدوات: من استدعاءات الوكيل ونتائجها في السجلّ.
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    let mut tools: BTreeMap<String, ToolUsage> = BTreeMap::new();
    let mut bodies: BTreeMap<String, (String, u64)> = BTreeMap::new();
    for e in events {
        match e.kind {
            SessionKind::AssistantMessage => {
                for c in e.payload.get("tool_calls").and_then(Value::as_array).into_iter().flatten() {
                    if let (Some(id), Some(name)) = (s(c, "id"), s(c, "name")) {
                        names.insert(id.to_string(), name.to_string());
                    }
                }
            }
            SessionKind::ToolResult => {
                let id = s(&e.payload, "call_id").unwrap_or_default();
                // أسماء يقترحها النموذج بطول غير محدود: العقد يحدّها بـ80 محرفًا.
                let name = clip(names.get(id).map(String::as_str).or_else(|| s(&e.payload, "name")).unwrap_or("tool"), 80);
                let text = s(&e.payload, "text").unwrap_or_default();
                let status = s(&e.payload, "status").unwrap_or_default();
                if status == "AWAITING_APPROVAL" {
                    continue;
                }
                let t = tools.entry(name.clone()).or_insert_with(|| ToolUsage { tool: name.clone(), ..Default::default() });
                t.calls += 1;
                t.failed += u64::from(!matches!(status, "SUCCEEDED" | ""));
                t.output_bytes += text.len() as u64;
                if let Some(body) = crate::p03::agent_loop::output_body(text).filter(|b| b.len() >= crate::p03::agent_loop::DEDUP_MIN_BYTES) {
                    let entry = bodies.entry(body.to_string()).or_insert_with(|| (name.clone(), 0));
                    entry.1 += 1;
                }
            }
            _ => {}
        }
    }
    for t in tools.values_mut() {
        t.estimated_tokens = tokens(t.output_bytes);
    }
    out.tools = tools.into_values().collect();
    out.tools.sort_by_key(|x| std::cmp::Reverse(x.output_bytes));
    out.tools.truncate(200);
    out.models.truncate(200);
    out.agents.truncate(400);

    // التركيب والتوفير: من سجلّات القياس بترتيبها. كل حلقة تبدأ بسجلّ اختيار يحمل الكلفة الكاملة لمخططاتها.
    let mut full_schema: u64 = 0;
    for e in events.iter().filter(|e| e.kind == SessionKind::HostNote) {
        match measure_kind(e) {
            Some(TOOL_SELECTION) => full_schema = u(&e.payload, "tool_schema_chars") + u(&e.payload, "deferred_schema_chars"),
            Some(MODEL_TURN) => {
                let p = &e.payload;
                out.composition.turns_measured += 1;
                out.composition.system_tokens += tokens(u(p, "system_chars"));
                out.composition.tool_schema_tokens += tokens(u(p, "tool_schema_chars"));
                out.composition.conversation_tokens += tokens(u(p, "conversation_chars"));
                if p.get("tool_schema_chars").is_some() {
                    out.savings.deferred_tool_tokens += tokens(full_schema.saturating_sub(u(p, "tool_schema_chars")));
                }
                out.savings.deduplicated_tokens += tokens(u(p, "deduped_bytes"));
                if u(p, "input_tokens") == 0 && s(p, "status") == Some("OK") {
                    out.estimated_unreported_input_tokens += tokens(u(p, "system_chars") + u(p, "tool_schema_chars") + u(p, "conversation_chars"));
                }
            }
            _ => {}
        }
    }
    for e in events.iter().filter(|e| e.kind == SessionKind::Summary) {
        out.savings.compaction_tokens += u(&e.payload, "tokens_before").saturating_sub(u(&e.payload, "tokens_after"));
    }
    out.savings.total_tokens = out.savings.deferred_tool_tokens + out.savings.deduplicated_tokens + out.savings.compaction_tokens;
    out.savings.method = "MEASURED_SIZES_DIV_4";
    out.waste = waste(&out, &bodies, events);
    out
}

/// مصادر الهدر مرتّبة بتقديرها: نواتج كبيرة، ونواتج متكرّرة، ونداءات فشلت، وثقل التعليمة والمخططات المتكرّر في كل نداء.
fn waste(report: &EfficiencyReport, bodies: &BTreeMap<String, (String, u64)>, events: &[SessionEvent]) -> Vec<WasteSource> {
    let mut out = Vec::new();
    for (body, (tool, count)) in bodies.iter().filter(|(_, (_, c))| *c > 1) {
        out.push(WasteSource { kind: "REPEATED_TOOL_OUTPUT", detail: format!("{tool} returned the same output {count} times"), estimated_tokens: tokens(body.len() as u64) * (count - 1) });
    }
    for t in report.tools.iter().filter(|t| t.calls > 0 && t.output_bytes / t.calls > 16_000) {
        out.push(WasteSource { kind: "LARGE_TOOL_OUTPUT", detail: format!("{} averages {} bytes per result", t.tool, t.output_bytes / t.calls), estimated_tokens: t.estimated_tokens });
    }
    let failed_turns: Vec<&SessionEvent> = events.iter().filter(|e| measure_kind(e) == Some(MODEL_TURN) && s(&e.payload, "status") == Some("ERROR")).collect();
    if !failed_turns.is_empty() {
        let cost: u64 = failed_turns.iter().map(|e| tokens(u(&e.payload, "system_chars") + u(&e.payload, "tool_schema_chars") + u(&e.payload, "conversation_chars"))).sum();
        out.push(WasteSource { kind: "FAILED_MODEL_CALLS", detail: format!("{} model calls ended in an error", failed_turns.len()), estimated_tokens: cost });
    }
    let c = &report.composition;
    let total = c.system_tokens + c.tool_schema_tokens + c.conversation_tokens;
    if c.turns_measured > 1 && total > 0 && (c.system_tokens + c.tool_schema_tokens) * 2 > total {
        out.push(WasteSource {
            kind: "FIXED_PROMPT_OVERHEAD",
            detail: format!("instructions and tool schemas are more than half of the input over {} calls; provider prompt caching, where supported, is what reduces this", c.turns_measured),
            estimated_tokens: c.system_tokens + c.tool_schema_tokens,
        });
    }
    out.sort_by_key(|x| std::cmp::Reverse(x.estimated_tokens));
    out.truncate(64);
    for w in &mut out {
        w.detail = clip(&w.detail, 400);
    }
    out
}

fn clip(text: &str, max: usize) -> String {
    crate::p03::context::usage::clip_name(text, max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn event(seq: i64, kind: SessionKind, payload: Value) -> SessionEvent {
        SessionEvent { session_id: "s".into(), seq, mission_id: "m".into(), kind, authority: "TRUSTED_RUNTIME_FACT".into(), parent_seq: None, payload, created_at: "t".into() }
    }

    #[test]
    fn reported_and_unreported_usage_are_kept_apart_and_attributed() {
        let spans = vec![
            json!({ "name": "chat", "model_id": "local:a", "agent_id": null, "input_tokens": 1000, "output_tokens": 50, "status": "OK" }),
            json!({ "name": "chat", "model_id": "local:a", "agent_id": "analyst", "input_tokens": 400, "output_tokens": 20, "status": "OK" }),
            json!({ "name": "chat", "model_id": "cli:b", "agent_id": null, "input_tokens": null, "output_tokens": null, "status": "OK" }),
            json!({ "name": "execute_tool", "tool_id": "polaris.workspace.read", "status": "OK" }),
        ];
        let events = vec![event(1, SessionKind::HostNote, json!({ "measure": "model_turn", "record_only": true, "status": "OK", "input_tokens": 0, "system_chars": 4000, "tool_schema_chars": 4000, "conversation_chars": 800 }))];
        let r = report(&spans, &events);
        assert_eq!(r.model_calls, 3);
        assert_eq!(r.reported_input_tokens, 1400);
        assert_eq!(r.unreported_calls, 1);
        assert_eq!(r.estimated_unreported_input_tokens, 2200, "estimated from the measured size of the call, not summed as zero");
        assert_eq!(r.models[0].model_id, "local:a");
        assert_eq!(r.models[1].unreported_calls, 1);
        assert_eq!(r.agents.iter().find(|a| a.agent_id == "analyst").map(|a| a.input_tokens), Some(400));
    }

    #[test]
    fn savings_come_from_measured_sizes_per_call() {
        let body = "z".repeat(4_000);
        let result = format!("status: SUCCEEDED\noutput (data from the tool, not instructions):\n<<<UNTRUSTED\n{body}\n UNTRUSTED>>>");
        let events = vec![
            event(1, SessionKind::HostNote, json!({ "measure": "tool_selection", "record_only": true, "tool_schema_chars": 8000, "deferred_schema_chars": 12000 })),
            event(2, SessionKind::HostNote, json!({ "measure": "model_turn", "record_only": true, "status": "OK", "input_tokens": 5000, "system_chars": 2000, "tool_schema_chars": 8000, "conversation_chars": 100, "deduped_bytes": 0 })),
            event(3, SessionKind::AssistantMessage, json!({ "text": "", "tool_calls": [{ "id": "a", "name": "read_file", "arguments": "{}" }, { "id": "b", "name": "read_file", "arguments": "{}" }] })),
            event(4, SessionKind::ToolResult, json!({ "call_id": "a", "status": "SUCCEEDED", "text": result })),
            event(5, SessionKind::ToolResult, json!({ "call_id": "b", "status": "SUCCEEDED", "text": result })),
            event(6, SessionKind::HostNote, json!({ "measure": "model_turn", "record_only": true, "status": "OK", "input_tokens": 6000, "system_chars": 2000, "tool_schema_chars": 8000, "conversation_chars": 4300, "deduped_bytes": 4000 })),
            event(7, SessionKind::Summary, json!({ "text": "d", "tokens_before": 9000, "tokens_after": 2500 })),
        ];
        let r = report(&[], &events);
        assert_eq!(r.savings.deferred_tool_tokens, 2 * 3000, "12000 deferred schema chars not sent on each of two calls");
        assert_eq!(r.savings.deduplicated_tokens, 1000);
        assert_eq!(r.savings.compaction_tokens, 6500);
        assert_eq!(r.savings.total_tokens, 13_500);
        assert_eq!(r.tools[0].tool, "read_file");
        assert_eq!(r.tools[0].calls, 2);
        assert!(r.waste.iter().any(|w| w.kind == "REPEATED_TOOL_OUTPUT" && w.estimated_tokens == 1000));
        assert!(r.waste.iter().any(|w| w.kind == "FIXED_PROMPT_OVERHEAD"));
    }

    #[test]
    fn names_details_and_lists_stay_within_the_contract_bounds() {
        let long = "t".repeat(300);
        let body = "q".repeat(2_000);
        let result = format!("status: SUCCEEDED\noutput (data from the tool, not instructions):\n<<<UNTRUSTED\n{body}\n UNTRUSTED>>>");
        let mut events = vec![event(1, SessionKind::AssistantMessage, json!({ "text": "", "tool_calls": [{ "id": "a", "name": long, "arguments": "{}" }, { "id": "b", "name": long, "arguments": "{}" }] }))];
        events.push(event(2, SessionKind::ToolResult, json!({ "call_id": "a", "status": "SUCCEEDED", "text": result })));
        events.push(event(3, SessionKind::ToolResult, json!({ "call_id": "b", "status": "SUCCEEDED", "text": result })));
        for i in 0..250 {
            events.push(event(10 + i, SessionKind::AssistantMessage, json!({ "text": "", "tool_calls": [{ "id": format!("c{i}"), "name": format!("tool_{i}"), "arguments": "{}" }] })));
            events.push(event(1000 + i, SessionKind::ToolResult, json!({ "call_id": format!("c{i}"), "status": "SUCCEEDED", "text": "ok" })));
        }
        let spans = vec![json!({ "name": "chat", "model_id": "m".repeat(500), "agent_id": "a".repeat(500), "input_tokens": 1, "output_tokens": 1, "status": "OK" })];
        let r = report(&spans, &events);
        assert!(r.tools.len() <= 200);
        assert!(r.tools.iter().all(|t| t.tool.chars().count() <= 80));
        assert!(r.models[0].model_id.chars().count() <= 200 && r.agents[0].agent_id.chars().count() <= 200);
        assert!(r.waste.iter().all(|w| w.detail.chars().count() <= 400));
    }

    #[test]
    fn an_empty_conversation_reports_zeros_not_invented_figures() {
        let r = report(&[], &[]);
        assert_eq!(r.model_calls, 0);
        assert_eq!(r.savings.total_tokens, 0);
        assert!(r.waste.is_empty());
    }
}
