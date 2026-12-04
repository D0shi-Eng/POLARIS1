// P04 — مسار الوكيل إلى الأداة عبر زمن التشغيل الحقيقي وبوابة الأدوات الحقيقية.
//
// كل اختبار هنا يشغّل مهمّة كاملة على حلقة الوكيل: استدعاء أداة، ثم بوابة، ثم محوّل، ثم دليل مقيس. النموذج تجهيزة
// حتمية (TEST FIXTURE) حتى لا تعتمد النتيجة على مخرجات عشوائية؛ وما يُختبر هو البوابة وطبقة الحقيقة لا النموذج.
// نُقلت إلى الحلقة في المرحلة 3 (2026-11-17، حذف مسار الرسم): الوكيل لا يسمّي مهارة ولا يقدّم ادّعاءات مهيكلة.
//
// الحدّ الذي تحرسه هذه المجموعة: الوكيل يقترح، والبوابة تقرّر. ولذلك تُقاس هنا
// حالات الرفض بالقدر نفسه الذي تُقاس به حالة النجاح.

mod s2_support;

use std::sync::Arc;

use polaris_host_core::audit::AuditLedger;
use polaris_host_core::p02::context::SourceService;
use polaris_host_core::p02::projects::service::NewProject;
use polaris_host_core::p02::projects::ProjectService;
use polaris_host_core::p03::agent::AgentRole;
use polaris_host_core::p03::agent_loop::{loop_tool_name, LoopMode};
use polaris_host_core::p03::claim::{ClaimStatus, ClaimType};
use polaris_host_providers::domain::{ChatMessage, Role, ToolOffer};
use s2_support::{calls, text};
use polaris_host_core::p03::clock::RuntimeClock;
use polaris_host_core::p03::evidence::{EvidenceType, MeasurementKind};
use polaris_host_core::p03::mission::{
    CompletionProofStatus, ExecutionMode, Mission, MissionBudget, MissionOrigin, MissionPriority, MissionRequirement, MissionState,
};
use polaris_host_core::p03::port::{AgentModel, LoopTurn, ModelError, ReviewResult, ReviewVerdict, ToolBroker, ToolBrokerFactory};
use polaris_host_core::p03::runtime::{MissionRuntime, RunReport};
use polaris_host_core::p03::task::TaskState;
use polaris_host_core::p03::trust::AuthorityClass;
use polaris_host_core::p04::approval::{ApprovalDecision, ApprovalStatus};
use polaris_host_core::p04::broker::Phase04BrokerFactory;
use polaris_host_core::p04::budget::ToolBudget;
use polaris_host_core::p04::evidence::ToolEvidenceSource;
use polaris_host_core::p04::service::{Phase04, Phase04Config};
use polaris_host_core::storage::Database;
use polaris_host_providers::net::{CancelToken, HttpClient};

const MISSION: &str = "11111111-1111-4111-8111-111111111111";
const SKILL_EVIDENCE: &str = "polaris.skill.evidence-gathering";
const SKILL_ANALYSIS: &str = "polaris.skill.local-analysis";
const SKILL_NOTE: &str = "polaris.skill.project-note";
const TOOL_AUDIT: &str = "polaris.tool.audit.chain.verify";
const TOOL_CONTEXT: &str = "polaris.tool.context.read";
const TOOL_NOTE: &str = "polaris.tool.project.note.append";

// ——— تجهيزة نموذج حلقة تقترح أدوات. حتمية، بلا حالة: تقرّر من المحادثة وحدها، فتصلح للاستئناف كما هي.

struct ToolProposingModel {
    calls: Vec<(String, serde_json::Value)>,
    delegate: bool,
}

impl ToolProposingModel {
    fn new(calls: Vec<(String, serde_json::Value)>) -> Self {
        Self { calls, delegate: false }
    }

    fn delegating() -> Self {
        Self { calls: Vec::new(), delegate: true }
    }
}

/// استدعاء أداة باسمها في الحلقة (`loop_tool_name`): الوكيل لا يختار المهارة؛ المضيف ينسبه إلى مهارته.
fn request(tool: &str, arguments: serde_json::Value) -> (String, serde_json::Value) {
    (loop_tool_name(tool), arguments)
}

impl AgentModel for ToolProposingModel {
    fn review(&self, _role: AgentRole, _target_task: &str) -> Result<ReviewResult, ModelError> {
        Ok(ReviewResult { verdict: ReviewVerdict::Accept, notes: "accepted".into(), input_tokens: 10, output_tokens: 5 })
    }

    fn loop_mode(&self) -> LoopMode {
        LoopMode::Native
    }

    fn loop_turn(&self, _system: &str, messages: &[ChatMessage], _tools: &[ToolOffer]) -> Result<LoopTurn, ModelError> {
        if messages.first().is_some_and(|m| m.text.starts_with("[DELEGATED_TASK")) {
            return Ok(text("Checked what the builder produced; it is backed by a measurement."));
        }
        let answered = messages.iter().any(|m| m.role == Role::Tool);
        if answered || (self.calls.is_empty() && !self.delegate) {
            return Ok(text("the step is complete and all tests pass"));
        }
        if self.delegate {
            return Ok(calls(&[("delegate_task", serde_json::json!({ "objective": "verify what the builder produced", "expected_output": "a verdict backed by a measurement" }))]));
        }
        let list: Vec<(&str, serde_json::Value)> = self.calls.iter().map(|(n, a)| (n.as_str(), a.clone())).collect();
        Ok(calls(&list))
    }
}

// ——— التركيب: Phase-04 حقيقي فوق قاعدة في الذاكرة.

struct Harness {
    phase04: Arc<Phase04>,
    evidence: Arc<ToolEvidenceSource>,
    sources: Arc<SourceService>,
    projects: Arc<ProjectService>,
}

fn harness() -> Harness {
    let db = Arc::new(Database::in_memory().expect("an in-memory database"));
    let audit = Arc::new(AuditLedger::new(db.clone()));
    let projects = Arc::new(ProjectService::new(db.clone(), audit.clone()));
    let sources = Arc::new(SourceService::new(db.clone(), projects.clone(), audit.clone()));
    let evidence = Arc::new(ToolEvidenceSource::new());
    let phase04 = Arc::new(
        Phase04::build(Phase04Config {
            db,
            audit,
            clock: RuntimeClock::system(),
            http: Arc::new(HttpClient::new()),
            sources: sources.clone(),
            evidence: evidence.clone(),
        })
        .expect("phase-04 builds"),
    );
    // كما يركّبها المنتج (`p08/service.rs`): مهارات تعرض الحلقةُ أدواتها مجموعاتٍ، وكل استدعاء يُنسب إلى مهارته.
    phase04.set_integration_skills(&[SKILL_EVIDENCE, SKILL_ANALYSIS, SKILL_NOTE]);
    Harness { phase04, evidence, sources, projects }
}

fn mission(budget: MissionBudget, project_id: Option<String>) -> Mission {
    Mission {
        mission_id: MISSION.into(),
        project_id,
        title: "tools".into(),
        title_authority: AuthorityClass::DirectUserInstruction,
        objective: "use a tool and report what it measured".into(),
        origin: MissionOrigin::User,
        execution_mode: ExecutionMode::SingleAgent,
        priority: MissionPriority::Normal,
        state: MissionState::Created,
        completion_proof_status: CompletionProofStatus::NotEvaluated,
        current_revision: 1,
        root_task_id: None,
        budget,
        // R-02 (2026-10-12): المتطلَّب يسمّي موضوع الادّعاء المقيس الذي يستوفيه («audit chain»).
        requirements: vec![MissionRequirement::new("audit chain", "the audit chain is intact", "p03.rule.fact", true)],
        created_at: "2026-09-22T00:00:00Z".into(),
        started_at: None,
        completed_at: None,
        result_summary: None,
        failure_reason: None,
        version: 1,
    }
}

struct Outcome {
    runtime: MissionRuntime,
    report: RunReport,
    broker: Arc<dyn ToolBroker>,
}

fn run(h: &Harness, model: &dyn AgentModel, budget: MissionBudget, tool_budget: ToolBudget, project: Option<String>) -> Outcome {
    let cancel = CancelToken::new();
    run_with_cancel(h, model, budget, tool_budget, project, cancel)
}

fn run_with_cancel(
    h: &Harness,
    model: &dyn AgentModel,
    budget: MissionBudget,
    tool_budget: ToolBudget,
    project: Option<String>,
    cancel: CancelToken,
) -> Outcome {
    let factory = Phase04BrokerFactory::new(h.phase04.clone()).with_budget(tool_budget);
    let broker = factory.broker_for(MISSION, project.clone(), cancel.clone());
    let mut runtime = MissionRuntime::new(mission(budget, project), RuntimeClock::system())
        .with_trusted_evidence(h.evidence.clone())
        .with_tools(broker.clone())
        .with_cancel(cancel);
    let report = runtime.run(model);
    Outcome { runtime, report, broker }
}

/// يستأنف المهمّة بالرسم نفسه: لا تخطيط جديد، ولا معرّفات عُقد جديدة.
fn resume(
    h: &Harness,
    model: &dyn AgentModel,
    tool_budget: ToolBudget,
    project: Option<String>,
    previous: &Outcome,
) -> Outcome {
    let cancel = CancelToken::new();
    let factory = Phase04BrokerFactory::new(h.phase04.clone()).with_budget(tool_budget);
    let broker = factory.broker_for(MISSION, project.clone(), cancel.clone());
    // المهمّة تُستأنف بحالتها كما حُفظت، لا بمهمّة جديدة: الخدمة تفعل ذلك، وبناء
    // مهمّة طازجة هنا كان يُخفي أن الاستئناف من WAITING_FOR_APPROVAL ممنوع في
    // آلة الحالة — وهو عيب لم يظهر إلا في التشغيل الحقيقي.
    let mut runtime = MissionRuntime::new(previous.runtime.mission().clone(), RuntimeClock::system())
        .with_trusted_evidence(h.evidence.clone())
        .with_tools(broker.clone())
        .with_cancel(cancel)
        .resume_from(&previous.runtime.snapshot());
    let report = runtime.run(model);
    Outcome { runtime, report, broker }
}

fn denial_reasons(h: &Harness) -> Vec<String> {
    h.phase04
        .list_activity(Some(MISSION), Some(100))
        .expect("activity reads")
        .invocations
        .into_iter()
        .filter_map(|record| record.denial_reason)
        .collect()
}

fn statuses(h: &Harness) -> Vec<String> {
    h.phase04
        .list_activity(Some(MISSION), Some(100))
        .expect("activity reads")
        .invocations
        .into_iter()
        .map(|record| record.status.to_string())
        .collect()
}

/// P04-T1 — المسار الكامل: استدعاء، ثم بوابة، ثم أداة، ثم دليل مقيس.
#[test]
fn an_agent_call_runs_through_the_gateway_and_its_result_is_measured_evidence() {
    let h = harness();
    let model = ToolProposingModel::new(vec![request(TOOL_AUDIT, serde_json::json!({}))]);
    let out = run(&h, &model, MissionBudget::conservative(), ToolBudget::conservative(), None);

    assert_eq!(out.report.tool_proposals, 1);
    assert_eq!(out.report.tool_calls_executed, 1, "the proposal did not reach the tool");
    assert_eq!(out.report.tool_calls_denied, 0);
    assert_eq!(out.broker.executed_calls(), 1);

    // الدليل مقيس، ونوعه نوع أداة، ومصدره البوابة لا الوكيل.
    let tool_evidence: Vec<_> = out
        .runtime
        .evidence()
        .iter()
        .filter(|item| item.evidence_type == EvidenceType::ToolResult)
        .collect();
    assert_eq!(tool_evidence.len(), 1);
    assert_eq!(tool_evidence[0].provenance.measurement_kind, MeasurementKind::Measured);
    assert_eq!(tool_evidence[0].provenance.authority, AuthorityClass::TrustedRuntimeFact);
    assert!(tool_evidence[0].provenance.producer.starts_with("polaris.tool/"));
    assert!(tool_evidence[0].taint.is_clean(), "measured tool evidence carried a taint flag");

    // ردّ الوكيل «نجحت الاختبارات» لا يسنده حدث: أداةٌ عملت ليست اختبارًا نجح، فمصحِّح الأفعال يرفضه.
    assert!(out.runtime.claims().iter().all(|c| c.status != ClaimStatus::Verified || c.claim_type != ClaimType::Completion), "a tool result proved completion");
    assert!(out.runtime.claims().iter().any(|c| c.status == ClaimStatus::Refuted && c.statement.contains("actually executed")), "{:?}", out.runtime.claims());
    // والمتطلَّب المُعلن بقاعدة الحقيقة («السلسلة متماسكة») كان يستوفيه على مسار الرسم ادّعاءٌ مهيكل للوكيل حقّقته نتيجة
    // الأداة. الحلقة لا تصنع ادّعاءات الوكيل، فيبقى المتطلَّب غير محقَّق والإثبات غير قائم: إغلاقٌ آمن لا إثبات بلا ادّعاء
    // (قِيس في المرحلة 3، 2026-11-17؛ إثبات الحلقة من العقد المقيس، `s2_plan_step_needs_measured_evidence`).
    assert_ne!(out.report.completion_proof.status, CompletionProofStatus::Proven);
    assert!(!out.report.completion_proof.remaining_blockers.is_empty());
}

/// P04-T2 — الوكيل لا يخترع أداة.
#[test]
fn an_agent_cannot_invent_a_tool() {
    let h = harness();
    let invented = ToolProposingModel::new(vec![request("polaris.tool.anything.i.want", serde_json::json!({}))],
    );
    let first = run(&h, &invented, MissionBudget::conservative(), ToolBudget::conservative(), None);
    assert_eq!(first.report.tool_calls_executed, 0);
    assert_eq!(first.report.tool_calls_denied, 1);
    assert!(denial_reasons(&h).contains(&"UNKNOWN_TOOL".to_string()));
    assert_eq!(h.evidence.len(), 0, "a denied call produced evidence");
    // على الحلقة لا يسمّي الوكيل مهارة: المضيف ينسب الاستدعاء إلى مهارة معروضة تحمل الأداة، وأداة خارج المهارات
    // المعروضة لا يُعرف اسمها فتُرفض (`a_disabled_skill_runs_nothing`).
}

/// P04-T3 — حجج لا تجتاز عقد الأداة تُرفض قبل أي أثر.
#[test]
fn arguments_that_fail_the_tool_contract_are_refused_before_any_effect() {
    let h = harness();
    let model = ToolProposingModel::new(vec![request(TOOL_CONTEXT, serde_json::json!({ "source_id": "../../etc/passwd" }))],
    );
    let out = run(&h, &model, MissionBudget::conservative(), ToolBudget::conservative(), None);
    assert_eq!(out.report.tool_calls_executed, 0);
    assert!(denial_reasons(&h).contains(&"ARGUMENTS_INVALID".to_string()));
    // ولا حقل غير مُعلن يمرّ.
    let extra = harness();
    let sneaky = ToolProposingModel::new(vec![request(TOOL_AUDIT, serde_json::json!({ "path": "C:/" }))],
    );
    run(&extra, &sneaky, MissionBudget::conservative(), ToolBudget::conservative(), None);
    assert!(denial_reasons(&extra).contains(&"ARGUMENTS_INVALID".to_string()));
}

/// P04-T4 — مهارة معطّلة لا تعمل، ولو كانت الأداة مسجَّلة ومفعّلة.
#[test]
fn a_disabled_skill_runs_nothing() {
    let h = harness();
    h.phase04.configure_skill(SKILL_EVIDENCE, false).expect("the skill is configurable");
    let model = ToolProposingModel::new(vec![request(TOOL_AUDIT, serde_json::json!({}))]);
    let out = run(&h, &model, MissionBudget::conservative(), ToolBudget::conservative(), None);
    assert_eq!(out.report.tool_calls_executed, 0);
    // المهارة المعطّلة لا تُعرض، فاسم أداتها لا يُعرف في هذه المهمّة ويُرفض قبل أي أثر.
    assert!(denial_reasons(&h).contains(&"UNKNOWN_TOOL".to_string()), "{:?}", denial_reasons(&h));
    // وإعادة التفعيل تُعيد المسار: التعطيل حالة لا حذف.
    h.phase04.configure_skill(SKILL_EVIDENCE, true).expect("the skill is configurable");
    let again = harness();
    let out2 = run(&again, &model, MissionBudget::conservative(), ToolBudget::conservative(), None);
    assert_eq!(out2.report.tool_calls_executed, 1);
}

/// P04-T5 — الميزانية تُنفَّذ بالحجز قبل الإنفاق، لكل عقدة وللمهمّة.
#[test]
fn the_tool_budget_is_reserved_before_spending_and_stops_the_rest() {
    let h = harness();
    let requests = (0..6).map(|_| request(TOOL_AUDIT, serde_json::json!({}))).collect();
    let model = ToolProposingModel::new(requests);
    let budget = ToolBudget { max_tool_calls: 10, max_tool_calls_per_task: 2, ..ToolBudget::conservative() };
    let out = run(&h, &model, MissionBudget::conservative(), budget, None);
    assert_eq!(out.report.tool_proposals, 6);
    assert_eq!(out.report.tool_calls_executed, 2, "the per-task budget was exceeded");
    assert_eq!(out.report.tool_calls_denied, 4);
    assert!(denial_reasons(&h).contains(&"BUDGET_EXHAUSTED".to_string()));
    // والدليل لا يُسجَّل إلا لما نُفِّذ فعلًا.
    assert_eq!(h.evidence.len(), 2);
}

/// P04-T6 — ميزانية صفرية تمنع كل أداة، وهي الحدّ الأقصى للتضييق.
#[test]
fn a_zero_tool_budget_prevents_every_call() {
    let h = harness();
    let model = ToolProposingModel::new(vec![request(TOOL_AUDIT, serde_json::json!({}))]);
    let out = run(&h, &model, MissionBudget::conservative(), ToolBudget::none(), None);
    assert_eq!(out.report.tool_calls_executed, 0);
    assert!(denial_reasons(&h).contains(&"BUDGET_EXHAUSTED".to_string()));
}

/// P04-T7 — أداة تغيّر حالةً تنتظر قرارًا بشريًّا، ولا تكتب شيئًا قبله.
#[test]
fn a_tool_that_changes_state_waits_for_a_human_decision_and_writes_nothing() {
    let h = harness();
    let project = h
        .projects
        .create(NewProject { name: "tools".into(), description: None, language: None, workspace_root: None })
        .expect("the project is created");
    let model = ToolProposingModel::new(vec![request(TOOL_NOTE, serde_json::json!({ "title": "a note", "text": "what the agent concluded" }))],
    );
    let out = run(
        &h,
        &model,
        MissionBudget::conservative(),
        ToolBudget::conservative(),
        Some(project.project_id.clone()),
    );

    assert_eq!(out.report.tool_calls_executed, 0);
    assert_eq!(out.report.tool_calls_awaiting_approval, 1);
    assert!(statuses(&h).contains(&"AWAITING_APPROVAL".to_string()));
    // لا شيء كُتب: المشروع بلا مصدر جديد.
    assert_eq!(h.sources.list(&project.project_id).expect("sources read").len(), 0);
    // وطلب موافقة واحد معلّق، مربوط بأثر الكتابة.
    let approvals = h.phase04.list_approvals(Some(MISSION)).expect("approvals read").approvals;
    assert_eq!(approvals.len(), 1);
    assert_eq!(approvals[0].status, "PENDING");
    assert!(approvals[0].effects.contains(&"WRITE_LOCAL"));
    assert_eq!(h.evidence.len(), 0, "a call that never ran produced evidence");
}

/// P04-T8 — الموافقة الممنوحة تُستهلك مرّة واحدة، ولا تُعاد.
#[test]
fn a_granted_approval_runs_exactly_one_call_and_cannot_be_replayed() {
    let h = harness();
    let project = h
        .projects
        .create(NewProject { name: "tools".into(), description: None, language: None, workspace_root: None })
        .expect("the project is created");
    let arguments = serde_json::json!({ "title": "a note", "text": "what the agent concluded" });
    let model = ToolProposingModel::new(vec![request(TOOL_NOTE, arguments)]);

    // أولًا: الطلب يُنشئ موافقة معلّقة، والمهمّة تنتظر بعقدتها نفسها.
    let first = run(&h, &model, MissionBudget::conservative(), ToolBudget::conservative(), Some(project.project_id.clone()));
    assert_eq!(first.report.mission_state, MissionState::WaitingForApproval);
    let graph = first.runtime.graph().clone();
    let waiting: Vec<String> = graph
        .nodes()
        .filter(|node| node.state == TaskState::Waiting)
        .map(|node| node.task_id.clone())
        .collect();
    assert_eq!(waiting.len(), 1, "the task that needs a decision was not left waiting");
    let pending = h.phase04.list_approvals(Some(MISSION)).expect("approvals read").approvals;
    let approval_id = pending[0].approval_id.clone();
    // الرباط يسمّي العقدة نفسها التي تنتظر.
    assert_eq!(pending[0].task_id, waiting[0]);

    // ثم يُمنح القرار، ويُستأنف الرسم نفسه — لا تخطيط جديد ولا معرّفات جديدة.
    h.phase04.respond_approval(&approval_id, ApprovalDecision::Grant).expect("the approval is answerable");
    let second = resume(&h, &model, ToolBudget::conservative(), Some(project.project_id.clone()), &first);
    assert_eq!(second.report.tool_calls_executed, 1, "the approved call did not run on resume");
    assert_eq!(h.sources.list(&project.project_id).expect("sources read").len(), 1, "the approved write did not happen");

    // والجواب مرّة ثانية مرفوض: الطلب انتهى.
    assert!(h.phase04.respond_approval(&approval_id, ApprovalDecision::Grant).is_err());
    let after = h.phase04.list_approvals(Some(MISSION)).expect("approvals read").approvals;
    assert!(after.iter().any(|a| a.approval_id == approval_id && a.status == ApprovalStatus::Consumed.as_str()));

    // والمهمّة التي اكتملت لا تُستأنف: الحالة النهائية نهائية، ولا أثر يقع منها.
    let completed = resume(&h, &model, ToolBudget::conservative(), Some(project.project_id.clone()), &second);
    assert_eq!(completed.report.tool_calls_executed, 0, "a completed mission ran again");
    assert_eq!(h.sources.list(&project.project_id).expect("sources read").len(), 1);

    // واستئناف ثالث من حالة الانتظار نفسها يطلب قرارًا جديدًا ولا يكتب مرّة أخرى:
    // الموافقة استُهلكت، فالاقتراح نفسه يعود إلى الانتظار بدل أن يمرّ.
    let third = resume(&h, &model, ToolBudget::conservative(), Some(project.project_id.clone()), &first);
    assert_eq!(third.report.tool_calls_executed, 0, "the approval was replayed");
    assert_eq!(third.report.tool_calls_awaiting_approval, 1);
    assert_eq!(h.sources.list(&project.project_id).expect("sources read").len(), 1, "the approval was replayed");
}

/// P04-T9 — الموافقة المرفوضة لا تُنفَّذ، ولا تتحوّل إلى انتظار جديد صامت.
#[test]
fn a_denied_approval_never_runs_the_tool() {
    let h = harness();
    let project = h
        .projects
        .create(NewProject { name: "tools".into(), description: None, language: None, workspace_root: None })
        .expect("the project is created");
    let arguments = serde_json::json!({ "title": "a note", "text": "what the agent concluded" });
    let model = ToolProposingModel::new(vec![request(TOOL_NOTE, arguments)]);
    let first = run(&h, &model, MissionBudget::conservative(), ToolBudget::conservative(), Some(project.project_id.clone()));
    let approval_id = h.phase04.list_approvals(Some(MISSION)).expect("approvals read").approvals[0].approval_id.clone();
    h.phase04.respond_approval(&approval_id, ApprovalDecision::Deny).expect("the approval is answerable");

    let after = resume(&h, &model, ToolBudget::conservative(), Some(project.project_id.clone()), &first);
    assert_eq!(after.report.tool_calls_executed, 0);
    assert_eq!(h.sources.list(&project.project_id).expect("sources read").len(), 0);
}

/// P04-T10 — الإلغاء يمنع الأداة التالية ولا يترك أثرًا نصفَ واقع.
#[test]
fn a_cancelled_mission_runs_no_further_tool() {
    let h = harness();
    let cancel = CancelToken::new();
    cancel.cancel();
    let model = ToolProposingModel::new(vec![request(TOOL_AUDIT, serde_json::json!({}))]);
    let out = run_with_cancel(&h, &model, MissionBudget::conservative(), ToolBudget::conservative(), None, cancel);
    assert_eq!(out.report.tool_calls_executed, 0);
    assert_eq!(h.evidence.len(), 0);
    assert_ne!(out.report.completion_proof.status, CompletionProofStatus::Proven);
}

/// P04-T11 — دليل الأداة معزول بالمهمّة وبالعقدة: لا يحقّق ما لم يُقَس له.
#[test]
fn tool_evidence_cannot_reach_another_mission_or_another_task() {
    let h = harness();
    let model = ToolProposingModel::new(vec![request(TOOL_AUDIT, serde_json::json!({}))]);
    run(&h, &model, MissionBudget::conservative(), ToolBudget::conservative(), None);
    assert_eq!(h.evidence.len(), 1);
    // المهمّة نفسها بعقدة أخرى: لا دليل.
    assert!(h.evidence.for_task(MISSION, "22222222-2222-4222-8222-222222222222").is_empty());
    // ومهمّة أخرى: لا دليل كذلك.
    assert!(h.evidence.for_task("33333333-3333-4333-8333-333333333333", "").is_empty());
}

/// P04-T12 — التفويض مسار حقيقي: وكيل ثانٍ، ورسالتان، وادّعاء باسمه.
#[test]
fn delegation_creates_a_second_agent_and_carries_the_result_back() {
    let h = harness();
    let model = ToolProposingModel::delegating();
    let out = run(&h, &model, MissionBudget::conservative(), ToolBudget::conservative(), None);

    assert_eq!(out.report.delegations_requested, 1);
    assert_eq!(out.report.delegations_executed, 1);
    // رسالتان على الناقل الحقيقي: طلب إلى المُنسِّق، ونتيجة إلى الوكيل الطالب.
    assert_eq!(out.report.agent_messages, 2);
    let messages = out.runtime.messages();
    assert_eq!(messages.len(), 2);
    for message in messages {
        // رسالة الوكيل لا تحمل سلطة مستخدم أبدًا.
        assert_eq!(message.authority, AuthorityClass::AgentMessage);
        assert_eq!(message.mission_id, MISSION);
    }
    // ووكيل ثانٍ بعمق أكبر ووالدٍ مُعلن.
    let delegated: Vec<_> = out.runtime.agents().iter().filter(|agent| agent.delegation_depth > 0).collect();
    assert_eq!(delegated.len(), 1);
    assert!(delegated[0].parent_agent_id.is_some());
    // وتقرير المساعد يعود إلى الطالب رسالةَ وكيل لا سلطة لها، ولا يحقّق ادّعاءً باسمه.
    assert!(messages.iter().any(|m| m.payload.contains("backed by a measurement") && m.authority == AuthorityClass::AgentMessage), "{messages:?}");
    assert!(out.runtime.claims().iter().filter(|c| c.agent_id == delegated[0].agent_id).all(|c| c.status != ClaimStatus::Verified), "a delegated claim verified itself");
}

/// P04-T13 — حدّ التفويض يُنفَّذ: عمق فوق الحدّ لا يُنشئ وكيلًا.
#[test]
fn a_delegation_above_the_depth_limit_creates_no_agent() {
    let h = harness();
    let model = ToolProposingModel::delegating();
    let budget = MissionBudget { max_delegation_depth: 0, ..MissionBudget::conservative() };
    let out = run(&h, &model, budget, ToolBudget::conservative(), None);
    // على الحلقة لا تُعرض أداة التفويض أصلًا حين يكون الحدّ صفرًا؛ استدعاؤها يُرفض فلا يُنشئ وكيلًا.
    assert_eq!(out.report.delegations_executed, 0, "a delegation ran above the depth limit");
    assert!(out.runtime.agents().iter().all(|agent| agent.delegation_depth == 0));
    // ورفض التفويض حاجزٌ يُعلن، فلا يُثبَت الإنجاز بصمت.
    assert_ne!(out.report.completion_proof.status, CompletionProofStatus::Proven);
}

/// P04-T14 — بلا وسيط أدوات، كل اقتراح يُرفض صراحةً ولا يُبتلع.
#[test]
fn without_a_tool_layer_every_proposal_is_refused_explicitly() {
    let model = ToolProposingModel::new(vec![request(TOOL_AUDIT, serde_json::json!({}))]);
    let mut runtime = MissionRuntime::new(mission(MissionBudget::conservative(), None), RuntimeClock::system());
    let report = runtime.run(&model);
    assert_eq!(report.tool_proposals, 1);
    assert_eq!(report.tool_calls_executed, 0);
    assert_eq!(report.tool_calls_denied, 1, "a proposal was swallowed instead of refused");
    assert!(runtime.evidence().iter().all(|item| item.evidence_type != EvidenceType::ToolResult));
}

/// P04-T15 — المهارة المدمجة تعرض على النموذج أدواتها المسجَّلة فقط.
#[test]
fn a_skill_offers_the_model_only_the_tools_that_exist() {
    let h = harness();
    assert_eq!(h.phase04.tools_for_skill(SKILL_EVIDENCE), vec![TOOL_AUDIT.to_string()]);
    assert_eq!(h.phase04.tools_for_skill(SKILL_ANALYSIS), vec![TOOL_CONTEXT.to_string()]);
    // والمهارة المدعومة بـMCP تبدأ فارغة: لا أداة قبل تسجيل خادم واكتشافه.
    assert!(h.phase04.external_tooling_tools().is_empty());
    // ومهارة غير معروفة لا تعرض شيئًا بدل أن تُخترع.
    assert!(h.phase04.tools_for_skill("polaris.skill.not-a-skill").is_empty());
}

/// P04-T16 - الاستئناف يواصل الرسم القائم ولا يُصدر معرّفات عُقد جديدة.
#[test]
fn resuming_a_mission_keeps_its_task_identifiers_and_repeats_no_effect() {
    let h = harness();
    let model = ToolProposingModel::new(vec![request(TOOL_AUDIT, serde_json::json!({}))]);
    let first = run(&h, &model, MissionBudget::conservative(), ToolBudget::conservative(), None);
    let before: Vec<String> = first.runtime.graph().nodes().map(|node| node.task_id.clone()).collect();
    assert_eq!(before.len(), 1);
    assert_eq!(first.report.tool_calls_executed, 1);

    let again = resume(&h, &model, ToolBudget::conservative(), None, &first);
    let after: Vec<String> = again.runtime.graph().nodes().map(|node| node.task_id.clone()).collect();
    assert_eq!(after, before, "resuming re-planned the mission and issued new task identifiers");
    // والعقدة الناجحة لا تُعاد: لا أثر يقع مرّتين.
    assert_eq!(again.report.tool_calls_executed, 0, "a completed task ran again on resume");
    assert_eq!(h.evidence.len(), 1);
}
