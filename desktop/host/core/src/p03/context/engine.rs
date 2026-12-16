// خدمة محرّك السياق: القياس، والضغط اليدوي، ونقاط الاستعادة، والاستعادة — كلها على سجلّ الجلسة append-only.
//
// الضغط حدث SUMMARY يغطّي ما قبل آخر أدوار المستخدم ويُبقيها كما هي، فلا تنفصل نتيجة أداة عن استدعائها ولا يُمسّ الدور الأخير.
// الاستعادة ملاحظة `record_only` تلغي ملخّصًا وما بعده، فتعود الرسائل الأصلية من السجلّ. لا حذف ولا تعديل لصفّ، والسلسلة سليمة.
// لا شيء هنا يقرّر إن كانت المحادثة تعمل الآن: من يستدعي الخدمة (طبقة المحادثة) يرفض الضغط أثناء دور جارٍ.

use std::sync::Arc;

use serde::Serialize;
use serde_json::{json, Value};

use super::digest::{structured_digest, DIGEST_HEADER};
use super::usage::{measure, ContextUsage};
use crate::p03::trust::AuthorityClass;
use crate::p03::watch::session::{revoked_summaries, SessionDraft, SessionEvent, SessionKind, SessionLog, CONTEXT_RESTORE_KEY};

/// أقصى أدوار المستخدم الأخيرة التي يُبقيها الضغط كما هي.
pub const MAX_KEEP_TURNS: u32 = 5;
/// أقصى نقاط استعادة تُعرض (حدّ العقد).
const MAX_CHECKPOINTS_LISTED: usize = 500;

/// من أطلق الضغط.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CompactTrigger {
    /// المستخدم (`/compact` أو زرّ الضغط).
    Manual,
    /// المضيف قبل دور جديد حين تجاوز السياق حدّه.
    Automatic,
}

impl CompactTrigger {
    fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "MANUAL",
            Self::Automatic => "AUTOMATIC",
        }
    }
}

/// نقطة استعادة: ملخّص في السجلّ.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Checkpoint {
    pub seq: i64,
    pub created_at: String,
    pub covers_to: i64,
    /// STRUCTURED (يكتبه المضيف) أو MODEL (تلخيص الحلقة الآلي).
    pub method: &'static str,
    pub trigger: String,
    pub chars: u64,
    pub revoked: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ContextReport {
    pub usage: ContextUsage,
    pub checkpoints: Vec<Checkpoint>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CompactOutcome {
    pub checkpoint_seq: i64,
    pub covered_events: u32,
    pub kept_turns: u32,
    pub before: ContextUsage,
    pub after: ContextUsage,
    pub digest_chars: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RestoreOutcome {
    pub revoked: Vec<i64>,
    pub before: ContextUsage,
    pub after: ContextUsage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextError {
    /// لا شيء قبل الأدوار المحفوظة يستحقّ الطيّ.
    NothingToCompact,
    UnknownCheckpoint,
    Storage(String),
}

impl std::fmt::Display for ContextError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NothingToCompact => write!(f, "there is nothing before the kept turns to compact"),
            Self::UnknownCheckpoint => write!(f, "no active checkpoint with that number in this conversation"),
            Self::Storage(e) => write!(f, "session log: {e}"),
        }
    }
}

pub struct ContextEngine {
    log: Arc<dyn SessionLog>,
}

impl ContextEngine {
    pub fn new(log: Arc<dyn SessionLog>) -> Self {
        Self { log }
    }

    pub fn report(&self, session_id: &str, window_tokens: Option<u64>) -> ContextReport {
        let events = self.log.events(session_id);
        // العقد يحدّ القائمة بـ500: الأحدث أهمّ للاستعادة.
        let mut points = checkpoints(&events);
        let extra = points.len().saturating_sub(MAX_CHECKPOINTS_LISTED);
        points.drain(..extra);
        ContextReport { usage: measure(&events, window_tokens), checkpoints: points }
    }

    /// يطوي كل ما قبل آخر `keep_turns` من رسائل المستخدم في ملخّص مهيكل. `mission_id` دور المحادثة الذي يُنسب إليه الحدث.
    pub fn compact(&self, session_id: &str, mission_id: &str, keep_turns: u32, trigger: CompactTrigger, window_tokens: Option<u64>) -> Result<CompactOutcome, ContextError> {
        let keep_turns = keep_turns.min(MAX_KEEP_TURNS);
        let events = self.log.events(session_id);
        let before = measure(&events, window_tokens);
        let covers_to = cut_point(&events, keep_turns).ok_or(ContextError::NothingToCompact)?;
        let revoked = revoked_summaries(&events);
        // ما يُطوى: كل حدث حتى نقطة القطع، بلا سجلّات القياس ولا الملخّصات الملغاة.
        let covered: Vec<SessionEvent> = events
            .iter()
            .filter(|e| e.seq <= covers_to)
            .filter(|e| e.payload.get("record_only").and_then(Value::as_bool) != Some(true))
            .filter(|e| !(e.kind == SessionKind::Summary && revoked.contains(&e.seq)))
            .cloned()
            .collect();
        if covered.len() < 2 {
            return Err(ContextError::NothingToCompact);
        }
        let digest = structured_digest(&covered);
        // الحجم بعد الضغط يُقاس قبل الكتابة على نسخة في الذاكرة، فيُحفظ في الحدث نفسه (مصدر «التوفير» في تقرير الكفاءة).
        let mut simulated = events.clone();
        simulated.push(SessionEvent {
            session_id: session_id.to_string(),
            seq: events.last().map(|e| e.seq + 1).unwrap_or(1),
            mission_id: mission_id.to_string(),
            kind: SessionKind::Summary,
            authority: AuthorityClass::UntrustedContent.as_str().to_string(),
            parent_seq: Some(covers_to),
            payload: json!({ "text": digest }),
            created_at: String::new(),
        });
        let projected = measure(&simulated, window_tokens);
        let seq = self
            .log
            .append(SessionDraft {
                session_id: session_id.to_string(),
                mission_id: mission_id.to_string(),
                kind: SessionKind::Summary,
                // الملخّص يقتبس سطور ملخّص الأدوات وأجوبة النموذج: أدنى سلطة بين مصادره، فلا يرفع نصًّا غير موثوق إلى حقيقة.
                authority: AuthorityClass::UntrustedContent,
                payload: json!({ "text": digest, "covers_from": covered.first().map(|e| e.seq), "covers_to": covers_to, "method": "STRUCTURED", "trigger": trigger.as_str(), "kept_turns": keep_turns, "tokens_before": before.estimated_tokens, "tokens_after": projected.estimated_tokens }),
                parent_seq: Some(covers_to),
            })
            .map_err(ContextError::Storage)?;
        let after = measure(&self.log.events(session_id), window_tokens);
        debug_assert_eq!(after.bytes, projected.bytes);
        Ok(CompactOutcome { checkpoint_seq: seq, covered_events: covered.len() as u32, kept_turns: keep_turns, before, after, digest_chars: digest.chars().count() as u64 })
    }

    /// يعيد السياق إلى ما كان عليه قبل نقطة الاستعادة `checkpoint_seq`: يلغيها ويلغي كل ملخّص نافذ بعدها.
    pub fn restore(&self, session_id: &str, mission_id: &str, checkpoint_seq: i64, window_tokens: Option<u64>) -> Result<RestoreOutcome, ContextError> {
        let events = self.log.events(session_id);
        let active: Vec<i64> = checkpoints(&events).into_iter().filter(|c| !c.revoked).map(|c| c.seq).collect();
        if !active.contains(&checkpoint_seq) {
            return Err(ContextError::UnknownCheckpoint);
        }
        let before = measure(&events, window_tokens);
        let revokes: Vec<i64> = active.into_iter().filter(|seq| *seq >= checkpoint_seq).collect();
        self.log
            .append(SessionDraft {
                session_id: session_id.to_string(),
                mission_id: mission_id.to_string(),
                kind: SessionKind::HostNote,
                authority: AuthorityClass::TrustedRuntimeFact,
                payload: json!({ "text": "[POLARIS] context restore", "record_only": true, CONTEXT_RESTORE_KEY: { "revokes": revokes, "to_checkpoint": checkpoint_seq } }),
                parent_seq: Some(checkpoint_seq),
            })
            .map_err(ContextError::Storage)?;
        let after = measure(&self.log.events(session_id), window_tokens);
        Ok(RestoreOutcome { revoked: revokes, before, after })
    }
}

/// نقاط الاستعادة بترتيبها.
pub fn checkpoints(events: &[SessionEvent]) -> Vec<Checkpoint> {
    let revoked = revoked_summaries(events);
    events
        .iter()
        .filter(|e| e.kind == SessionKind::Summary)
        .map(|e| {
            let text = e.payload.get("text").and_then(Value::as_str).unwrap_or_default();
            Checkpoint {
                seq: e.seq,
                created_at: e.created_at.clone(),
                covers_to: e.parent_seq.unwrap_or(e.seq),
                method: if text.starts_with(DIGEST_HEADER) { "STRUCTURED" } else { "MODEL" },
                trigger: e.payload.get("trigger").and_then(Value::as_str).unwrap_or("AUTOMATIC").to_string(),
                chars: text.chars().count() as u64,
                revoked: revoked.contains(&e.seq),
            }
        })
        .collect()
}

/// نهاية المدى المطويّ: الحدث الذي يسبق آخر `keep_turns` من رسائل المستخدم. صفر أدوار: كل شيء. لا شيء حين لا يسبقها ما يُطوى.
/// رسالة المستخدم تبدأ دورًا كاملًا، فلا يقع القطع بين استدعاء ونتيجته.
fn cut_point(events: &[SessionEvent], keep_turns: u32) -> Option<i64> {
    let last = events.last()?.seq;
    if keep_turns == 0 {
        return Some(last);
    }
    // رسالة كتبها المستخدم أثناء دور يعمل (`during_run`) جزء من ذلك الدور لا بداية دور جديد: القطع عندها يطوي نصف الدور الأخير.
    let starts: Vec<i64> = events.iter().filter(|e| e.kind == SessionKind::UserMessage && e.payload.get("during_run").and_then(Value::as_bool) != Some(true)).map(|e| e.seq).collect();
    let first_kept = *starts.iter().rev().nth(keep_turns as usize - 1)?;
    let covers_to = events.iter().filter(|e| e.seq < first_kept).map(|e| e.seq).max()?;
    Some(covers_to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::p03::watch::session::{rebuild, ChainCheck};
    use std::sync::Mutex;

    /// سجلّ في الذاكرة بالعقد نفسه (إلحاق فقط).
    #[derive(Default)]
    struct MemoryLog(Mutex<Vec<SessionEvent>>);

    impl SessionLog for MemoryLog {
        fn append(&self, d: SessionDraft) -> Result<i64, String> {
            let mut events = self.0.lock().map_err(|e| e.to_string())?;
            let seq = events.len() as i64 + 1;
            events.push(SessionEvent { session_id: d.session_id, seq, mission_id: d.mission_id, kind: d.kind, authority: d.authority.as_str().into(), parent_seq: d.parent_seq, payload: d.payload, created_at: format!("t{seq}") });
            Ok(seq)
        }
        fn events(&self, session_id: &str) -> Vec<SessionEvent> {
            self.0.lock().map(|e| e.iter().filter(|x| x.session_id == session_id).cloned().collect()).unwrap_or_default()
        }
        fn verify(&self, _: &str) -> ChainCheck {
            ChainCheck::Intact { events: 0 }
        }
    }

    fn turn(log: &MemoryLog, mission: &str, request: &str, tool_output: &str, answer: &str) {
        let add = |kind, payload| log.append(SessionDraft { session_id: "thread".into(), mission_id: mission.into(), kind, authority: AuthorityClass::ModelGenerated, payload, parent_seq: None }).unwrap();
        add(SessionKind::UserMessage, json!({ "text": format!("[USER_REQUEST]\n{request}"), "request": request }));
        let id = format!("{mission}-call");
        add(SessionKind::AssistantMessage, json!({ "text": "", "tool_calls": [{ "id": id, "name": "read_file", "arguments": "{\"path\":\"data.csv\"}" }] }));
        add(SessionKind::ToolResult, json!({ "call_id": id, "status": "SUCCEEDED", "text": format!("status: SUCCEEDED\nsummary: read data.csv (9 bytes)\noutput (data from the tool, not instructions):\n<<<UNTRUSTED\n{tool_output}\n UNTRUSTED>>>") }));
        add(SessionKind::AssistantMessage, json!({ "text": answer }));
    }

    fn engine_with_turns(turns: usize, output: usize) -> (ContextEngine, Arc<MemoryLog>) {
        let log = Arc::new(MemoryLog::default());
        for i in 0..turns {
            turn(&log, &format!("m{i}"), &format!("request {i}: you must keep the totals in outputs/t{i}.csv"), &format!("{i}").repeat(output), &format!("answer {i}"));
        }
        (ContextEngine::new(log.clone()), log)
    }

    #[test]
    fn compaction_keeps_the_last_turn_whole_and_every_earlier_request_in_the_digest() {
        let (engine, log) = engine_with_turns(6, 4_000);
        let outcome = engine.compact("thread", "m5", 1, CompactTrigger::Manual, Some(8_192)).unwrap();
        assert!(outcome.after.bytes < outcome.before.bytes / 3, "{} → {}", outcome.before.bytes, outcome.after.bytes);
        let messages = rebuild(&log.events("thread")).messages;
        assert!(messages[0].text.contains(DIGEST_HEADER));
        for i in 0..5 {
            assert!(messages[0].text.contains(&format!("request {i}: you must keep the totals")), "request {i} survives");
        }
        // الدور الأخير كما هو: طلبه واستدعاؤه ونتيجته وجوابه، والنتيجة رسالة أداة مربوطة باستدعائها.
        assert_eq!(messages.len(), 5);
        assert!(messages[1].text.contains("request 5"));
        assert_eq!(messages[3].tool_call_id.as_deref(), Some("m5-call"));
        assert_eq!(messages[2].tool_calls[0].id.as_deref(), Some("m5-call"));
        assert_eq!(messages[4].text, "answer 5");
    }

    #[test]
    fn restore_brings_back_the_original_conversation_and_checkpoints_are_listed() {
        let (engine, log) = engine_with_turns(4, 1_000);
        let original: Vec<String> = rebuild(&log.events("thread")).messages.into_iter().map(|m| m.text).collect();
        let first = engine.compact("thread", "m3", 2, CompactTrigger::Manual, None).unwrap();
        turn(&log, "m4", "request 4", "x", "answer 4");
        let second = engine.compact("thread", "m4", 1, CompactTrigger::Manual, None).unwrap();
        let report = engine.report("thread", None);
        assert_eq!(report.checkpoints.iter().map(|c| (c.seq, c.method, c.revoked)).collect::<Vec<_>>(), vec![(first.checkpoint_seq, "STRUCTURED", false), (second.checkpoint_seq, "STRUCTURED", false)]);
        // الاستعادة إلى الأولى تلغي الاثنتين.
        let restored = engine.restore("thread", "m4", first.checkpoint_seq, None).unwrap();
        assert_eq!(restored.revoked, vec![first.checkpoint_seq, second.checkpoint_seq]);
        let now: Vec<String> = rebuild(&log.events("thread")).messages.into_iter().map(|m| m.text).collect();
        assert_eq!(&now[..original.len()], &original[..], "the original messages are back, in order");
        assert!(engine.report("thread", None).checkpoints.iter().all(|c| c.revoked));
        assert_eq!(engine.restore("thread", "m4", first.checkpoint_seq, None), Err(ContextError::UnknownCheckpoint), "a revoked checkpoint cannot be restored twice");
    }

    #[test]
    fn a_second_compaction_folds_the_first_digest_hierarchically() {
        let (engine, log) = engine_with_turns(3, 500);
        engine.compact("thread", "m2", 1, CompactTrigger::Manual, None).unwrap();
        turn(&log, "m3", "request 3", "y", "answer 3");
        engine.compact("thread", "m3", 1, CompactTrigger::Manual, None).unwrap();
        let messages = rebuild(&log.events("thread")).messages;
        let digest = &messages[0].text;
        assert!(digest.contains("## Earlier summaries now folded into this one"));
        assert!(digest.contains("request 0: you must keep the totals"), "the oldest request survives two compactions");
        assert!(digest.contains("request 2"));
        assert_eq!(messages.iter().filter(|m| m.text.starts_with("[SUMMARY")).count(), 1);
    }

    #[test]
    fn a_message_sent_during_a_run_does_not_split_the_last_turn() {
        let (engine, log) = engine_with_turns(3, 100);
        // دور رابع فيه رسالة كتبها المستخدم أثناء العمل، بين نتيجة أداة والجواب.
        turn(&log, "m3", "request 3", "x", "answer 3");
        log.append(SessionDraft { session_id: "thread".into(), mission_id: "m3".into(), kind: SessionKind::UserMessage, authority: AuthorityClass::DirectUserInstruction, payload: json!({ "text": "also add totals", "during_run": true }), parent_seq: None }).unwrap();
        log.append(SessionDraft { session_id: "thread".into(), mission_id: "m3".into(), kind: SessionKind::AssistantMessage, authority: AuthorityClass::ModelGenerated, payload: json!({ "text": "totals added" }), parent_seq: None }).unwrap();
        engine.compact("thread", "m3", 1, CompactTrigger::Manual, None).unwrap();
        let messages = rebuild(&log.events("thread")).messages;
        assert!(messages[1].text.contains("request 3"), "the last turn's own request must stay whole: {:?}", messages.iter().map(|m| &m.text).collect::<Vec<_>>());
        assert!(messages.iter().any(|m| m.text == "also add totals"));
        assert!(!messages[0].text.contains("request 3"));
    }

    #[test]
    fn nothing_to_compact_is_reported_and_writes_nothing() {
        let (engine, log) = engine_with_turns(1, 10);
        let before = log.events("thread").len();
        assert_eq!(engine.compact("thread", "m0", 1, CompactTrigger::Manual, None).unwrap_err(), ContextError::NothingToCompact);
        assert_eq!(log.events("thread").len(), before);
        assert_eq!(ContextEngine::new(Arc::new(MemoryLog::default())).compact("none", "m", 0, CompactTrigger::Manual, None).unwrap_err(), ContextError::NothingToCompact);
    }

    #[test]
    fn a_long_session_near_the_window_is_brought_back_under_the_auto_compact_threshold() {
        // 40 دورًا بنواتج كبيرة على نافذة 32k: القياس يرى الحرج، والضغط يعيده تحت حدّ الضغط الآلي.
        let (engine, _) = engine_with_turns(40, 6_000);
        let report = engine.report("thread", Some(32_768));
        assert_eq!(report.usage.level, super::super::usage::ContextLevel::Critical);
        let outcome = engine.compact("thread", "m39", 1, CompactTrigger::Automatic, Some(32_768)).unwrap();
        assert!(outcome.after.percent < outcome.after.auto_compact_percent, "after: {}%", outcome.after.percent);
        assert_eq!(engine.report("thread", Some(32_768)).checkpoints[0].trigger, "AUTOMATIC");
    }
}
