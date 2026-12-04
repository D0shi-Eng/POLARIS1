// رسائل الوكلاء على ناقل المهمّة: سلطتها رسالة وكيل دائمًا. تفويض مسار الرسم حُذف (المرحلة 3، 2026-11-17)؛ التفويض في `agentic.rs`.

use super::*;

impl MissionRuntime {
    /// رسالة وكيل واحدة. سلطتها `AGENT_MESSAGE` دائمًا، ولا ترتفع.
    pub(super) fn agent_message(&self, sender: &str, recipient: Recipient, message_type: MessageType, payload: &str) -> AgentMessage {
        AgentMessage {
            message_id: self.clock.id(),
            mission_id: self.mission.mission_id.clone(),
            sender_agent_id: sender.to_string(),
            recipient,
            message_type,
            created_at: self.clock.now(),
            causation_id: None,
            correlation_id: None,
            payload: payload.chars().take(2000).collect(),
            taint: Taint::with(TaintFlag::ModelGenerated),
            authority: AuthorityClass::AgentMessage,
        }
    }
}
