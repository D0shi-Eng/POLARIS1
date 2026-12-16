// عمليات السياق والرموز للمحادثة (محرّك السياق ومحرّك ترشيد الرموز، 2026-12-16):
//   conversation.context  — حجم السياق الآن مقابل نافذة النموذج الموجَّه إليه، وأسباب تضخّمه، ونقاط الاستعادة.
//   conversation.compact  — ضغط يدوي بملخّص مهيكل يكتبه المضيف (لا نداء نموذج).
//   conversation.restore  — العودة إلى ما قبل نقطة استعادة.
//   usage.efficiency      — الاستهلاك الفعلي والمقدَّر، والتوفير المحقّق، ومصادر الهدر.
//
// لا عملية هنا تشغّل أداة أو نموذجًا. الضغط والاستعادة حدثان يُلحقان بسجلّ الجلسة، ويُرفضان أثناء دور جارٍ أو ينتظر قرارًا.

use std::sync::Arc;

use serde_json::{json, Value};

use crate::ipc::errors::{DesktopErrorCategory, HostError};
use crate::p03::context::{CompactTrigger, ContextEngine, ContextError};
use crate::p03::watch::efficiency;
use crate::p03::watch::session::SessionLog;

use super::conversation::ConversationError;
use super::service::Phase08;

/// الجلسة التي تحمل سياق المحادثة، ونموذجها الموجَّه إليه ونافذته.
struct Target {
    session_id: String,
    model_id: Option<String>,
    window: Option<u64>,
}

fn target(p08: &Phase08, mission_id: &str) -> Result<Target, HostError> {
    if !crate::ids::is_uuid_v4(mission_id) {
        return Err(HostError::validation("mission_id is not valid").at("/mission_id"));
    }
    let p03 = p08.conversations.runtime().map_err(conversation_error)?;
    if p03.repository.load(mission_id).is_err() {
        return Err(HostError::validation("no such mission").at("/mission_id"));
    }
    // الجلسة كما يختارها زمن التشغيل: محادثة الدور إن كان دورًا، وإلا المهمّة نفسها.
    let session_id = p08.conversations.thread_of(mission_id);
    // النافذة للدور التالي: آخر دور في المحادثة يرث اختيار النموذج.
    let last = p08.conversations.thread_missions(&session_id).last().cloned().unwrap_or_else(|| mission_id.to_string());
    let routed = p03.routed_window(&last);
    Ok(Target { session_id, model_id: routed.as_ref().map(|(m, _)| m.clone()), window: routed.and_then(|(_, w)| w) })
}

fn engine(p08: &Phase08) -> ContextEngine {
    let log: Arc<dyn SessionLog> = p08.sessions.clone();
    ContextEngine::new(log)
}

pub fn context(p08: &Phase08, payload: &Value) -> Result<Value, HostError> {
    let t = target(p08, text(payload, "mission_id")?)?;
    let report = engine(p08).report(&t.session_id, t.window);
    Ok(json!({ "context": { "model_id": t.model_id, "window_known": t.window.is_some(), "usage": report.usage, "checkpoints": report.checkpoints } }))
}

pub fn compact(p08: &Phase08, payload: &Value) -> Result<Value, HostError> {
    let mission_id = text(payload, "mission_id")?;
    let keep_turns = payload.get("keep_turns").and_then(Value::as_u64).unwrap_or(1).min(u64::from(crate::p03::context::MAX_KEEP_TURNS)) as u32;
    let t = target(p08, mission_id)?;
    let (last, _) = p08.conversations.idle_last_turn(&t.session_id).map_err(conversation_error)?;
    let outcome = engine(p08).compact(&t.session_id, &last, keep_turns, CompactTrigger::Manual, t.window).map_err(context_error)?;
    Ok(json!({ "compaction": outcome }))
}

pub fn restore(p08: &Phase08, payload: &Value) -> Result<Value, HostError> {
    let mission_id = text(payload, "mission_id")?;
    let checkpoint = payload.get("checkpoint_seq").and_then(Value::as_i64).ok_or_else(|| HostError::validation("checkpoint_seq is absent").at("/checkpoint_seq"))?;
    let t = target(p08, mission_id)?;
    let (last, _) = p08.conversations.idle_last_turn(&t.session_id).map_err(conversation_error)?;
    let outcome = engine(p08).restore(&t.session_id, &last, checkpoint, t.window).map_err(context_error)?;
    Ok(json!({ "restore": outcome }))
}

pub fn token_efficiency(p08: &Phase08, payload: &Value) -> Result<Value, HostError> {
    let t = target(p08, text(payload, "mission_id")?)?;
    let missions = {
        let turns = p08.conversations.thread_missions(&t.session_id);
        if turns.is_empty() { vec![t.session_id.clone()] } else { turns }
    };
    let spans: Vec<Value> = missions.iter().flat_map(|m| p08.spans.for_mission(m)).collect();
    let events = p08.sessions.events(&t.session_id);
    Ok(json!({ "efficiency": efficiency::report(&spans, &events), "turns": missions.len() }))
}

fn text<'a>(payload: &'a Value, key: &str) -> Result<&'a str, HostError> {
    payload.get(key).and_then(Value::as_str).ok_or_else(|| HostError::validation(format!("{key} is absent")).at(format!("/{key}")))
}

fn conversation_error(e: ConversationError) -> HostError {
    match e {
        ConversationError::StillRunning | ConversationError::AwaitingDecision => HostError::new(DesktopErrorCategory::ConfigUnavailable, "CONFLICT", e.to_string()),
        ConversationError::UnknownMission | ConversationError::InvalidMission => HostError::validation(e.to_string()).at("/mission_id"),
        other => HostError::new(DesktopErrorCategory::ConfigUnavailable, "DEPENDENCY_UNAVAILABLE", other.to_string()),
    }
}

fn context_error(e: ContextError) -> HostError {
    match e {
        ContextError::NothingToCompact => HostError::new(DesktopErrorCategory::ConfigUnavailable, "CONFLICT", e.to_string()),
        ContextError::UnknownCheckpoint => HostError::validation(e.to_string()).at("/checkpoint_seq"),
        ContextError::Storage(_) => HostError::new(DesktopErrorCategory::ConfigUnavailable, "DEPENDENCY_UNAVAILABLE", e.to_string()),
    }
}
