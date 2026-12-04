// محوّل الإنتاج لمنفذ `AgentModel`: كل استدعاء وكيل يمرّ باستدعاء Phase-02.
//
// لماذا عبر `InvocationService` لا عبر مزوّد مباشرةً: التوجيه وسياسة المحلّية
// وبوابة الخروج وحلّ السرّ كلها هناك، وقد أُغلقت في Phase-02. الوكيل هنا لا يختار
// نقطة نهاية ولا يرى سرًّا ولا يتجاوز سياسة (البند 39/108/130).
//
// المخرجات مهيكلة وتُتحقَّق بصرامة (البند 109/110): نصّ لا يُحلَّل إلى تحكّم موثوق.
// ولا إعادة محاولة مخفية هنا: نداء مزوّد لم تحجزه الميزانية هو إنفاق غير مأذون،
// فالفشل يعود إلى المُنسِّق حيث تعيش الميزانية.

use std::sync::Arc;

use polaris_host_providers::domain::messages::{is_protocol_tool_name, ChatMessage, FinishReason, ProposedToolCall, ReasoningEffort, ResponseFormat, Role, ToolOffer};
use polaris_host_providers::domain::ModelCapability;
use serde::Deserialize;

use super::agent::AgentRole;
use super::cancel::MissionRunHandle;
use super::clock::RuntimeClock;
use super::port::{
    AgentContextKind, AgentContextProvider, AgentContextRequest, AgentModel, ModelError, ReviewResult, ReviewInput, ReviewVerdict,
};
use super::prompt::{PromptPlan, PromptRole, AGENT_SYSTEM_POLICY};
use crate::p02::invocation::result::InvokeStatus;
use crate::p02::invocation::service::{InvocationService, InvokeInput};
use crate::p02::routing::RoutingMode;

/// كيف يُطلب المخرَج المهيكل من المزوّد.
///
/// العيب الذي أغلقه هذا النوع: كان المحوّل يطلب وضع JSON من المزوّد في كل نداء.
/// خادم OpenAI-compatible عامّ لا يُعلن هذه القدرة، ومحوّل Phase-02 يرفض طلب
/// قدرة غير مُعلنة بدل تجاهلها صامتًا — وهو الصواب. النتيجة أن كل نداء وكيل كان
/// يُرفض `UNSUPPORTED_CAPABILITY`، فلا تعمل مهمّة على مزوّد محلّي إطلاقًا.
///
/// الإصلاح ليس إضعاف رفض Phase-02، بل أن يكفّ Phase-03 عن طلب ما لم يُعلَن.
/// الضمان البنيوي ليس وضع JSON عند المزوّد أصلًا: هو التفكيك الصارم عندنا —
/// أول كائن JSON يُستخرج، ثم يُفكَّك بعقد مغلق يرفض أي حقل غير مُعلن. وضع المزوّد
/// تحسينٌ فوق ذلك حين يُعلنه، لا شرطٌ لصحّته.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StructuredOutputMode {
    /// يُطلب وضع JSON من المزوّد. لا يُستعمل إلا مع نموذج يُعلن هذه القدرة.
    ProviderJsonMode,
    /// العقد في المُوجِّه، والتحقق عندنا. الوضع الافتراضي لأي مزوّد لم يُعلن القدرة.
    ContractInPromptOnly,
}

/// ما يربط وكلاء مهمّة واحدة بنموذجها وسياقها. يُبنى من سياسة المهمّة والمشروع،
/// ولا يحمل نقطة نهاية ولا سرًّا.
#[derive(Debug, Clone)]
pub struct MissionModelBinding {
    pub project_id: Option<String>,
    pub context_source_ids: Vec<String>,
    pub routing_mode: RoutingMode,
    pub model_id: Option<String>,
    pub required_capabilities: Vec<ModelCapability>,
    pub max_output_tokens: Option<u32>,
    pub timeout_ms: Option<u64>,
    /// مهلة الخمول لبثّ النداء (Phase-08). معها يصير `timeout_ms` سقفًا مطلقًا لبثّ يتقدّم.
    pub idle_timeout_ms: Option<u64>,
    pub structured_output: StructuredOutputMode,
    /// جهد الاستدلال المخفي لنداءات الوكيل (Phase-08). قِيس: الاستدلال غير المحدود استهلك سقف
    /// المخرجات كله فعاد الردّ فارغًا بسبب الطول بعد ست دقائق.
    pub reasoning_effort: Option<ReasoningEffort>,
    /// عرض الأدوات بصيغة الاستدعاء الأصيل حيث ينقلها محوّل المزوّد (خطة 2026-10-05، B3). قِيس 2026-10-05:
    /// خادم Bonsai المحلي أعاد `tool_calls` صحيحة من أول نداء. عقد JSON النصّي يبقى رجوعًا كاملًا.
    pub native_tools: bool,
    /// نموذج المراجِع (E6): بعيد وغير نموذج التنفيذ. حين يوجد تجري المراجعة عليه بموجّه مستقلّ (لا يشارك سجلّ المحادثة:
    /// ذاكرة نموذج آخر لا تفيده، والسياق النظيف هو ما يجعل المراجعة مستقلّة)، وتُسجَّل `INDEPENDENT_MODEL_REVIEW`.
    pub review_model_id: Option<String>,
    /// عدد نداءات التنفيذ الأولى التي تجري معًا لخطوات مستقلّة (E4): 1 للمحلي، وحتى 3 للبعيد.
    pub parallel_steps: usize,
}

impl MissionModelBinding {
    /// ربط افتراضي: النموذج الافتراضي المُعلن، بلا قدرات إضافية مطلوبة.
    pub fn default_model() -> Self {
        Self {
            project_id: None,
            context_source_ids: Vec::new(),
            routing_mode: RoutingMode::DefaultModel,
            model_id: None,
            required_capabilities: Vec::new(),
            // Phase-08: نموذج محلي حقيقي يكتب نماذج محتوى المخرجات (عرض كامل بشرائحه) في
            // استدعاء واحد، وقد يعمل على المعالج؛ السقفان رُفعا لذلك، ويبقيان سقفين.
            max_output_tokens: Some(4_096),
            // Phase-08 (قِيس: تسعة نداءات قُطعت عند 300 ثانية بمهلة مطلقة، والنموذج المحلي يولّد
            // 7–27 محرفًا في الثانية، فالسقف 4096 رمزًا لا يكتمل في 300 ثانية أصلًا). الآن: خمول 180
            // ثانية يقطع بثًّا صامتًا (عالق أو في طابور)، وسقف مطلق 600 ثانية يطابق ما يحتاجه سقف
            // الرموز نفسه. ما زال كلاهما حدًّا، وما زالت ميزانية وقت المهمّة فوقهما.
            timeout_ms: Some(600_000),
            idle_timeout_ms: Some(180_000),
            reasoning_effort: Some(ReasoningEffort::Low),
            native_tools: true,
            review_model_id: None,
            parallel_steps: 1,
            // الافتراض: لا نطلب قدرة لم تُعلَن. من أراد وضع JSON عند المزوّد
            // يطلب القدرة `Json` في `required_capabilities` كذلك، فيختار
            // التوجيهُ نموذجًا يُعلنها بدل أن يُرفض النداء بعد اختياره.
            structured_output: StructuredOutputMode::ContractInPromptOnly,
        }
    }

    /// ربط يطلب وضع JSON من المزوّد، ويُلزم التوجيه باختيار نموذج يُعلنه.
    pub fn with_provider_json_mode(mut self) -> Self {
        self.structured_output = StructuredOutputMode::ProviderJsonMode;
        if !self.required_capabilities.contains(&ModelCapability::Json) {
            self.required_capabilities.push(ModelCapability::Json);
        }
        self
    }
}

/// ما يعود من استدعاء واحد: النصّ، ورموزه كما قاسها المزوّد.
struct CallOutcome {
    text: String,
    input_tokens: u64,
    /// RC-4a: رموز الإدخال من ذاكرة البادئة كما أبلغ بها المزوّد.
    cached_input_tokens: u64,
    output_tokens: u64,
    /// استدعاءات الأدوات الأصيلة، إن عُرضت وطلبها النموذج. اقتراحات تمرّ بالبوابة كأيّ اقتراح.
    tool_calls: Vec<ProposedToolCall>,
    /// الاستدلال الظاهر كما بثّه النموذج (2026-10-06)، ليُعاد إلى مزوّد يشترطه في حلقة الوكيل.
    reasoning: Option<String>,
    /// R-37: انتهى الردّ عند سقف المخرجات.
    finished_by_length: bool,
}

/// محوّل الإنتاج.
pub struct Phase02AgentModel {
    invocations: Arc<InvocationService>,
    clock: RuntimeClock,
    session: String,
    binding: MissionModelBinding,
    mission_objective: String,
    /// مقبض التشغيل، إن وُجد. يُسجَّل فيه كل استدعاء قائم ليُلغى أثناء الطيران.
    run: Option<MissionRunHandle>,
    /// الأدوات المتاحة تحت مهارة، كما يعلنها زمن التشغيل للنموذج. أسماء مسجَّلة
    /// لا دعوة مفتوحة: النموذج لا يستطيع اختراع أداة، ويُرفض اسم خارج القائمة.
    offered_tools: Vec<String>,
    offered_skill: Option<String>,
    /// وصف كل أداة معروضة (Phase-08): من السجل، ليعرف النموذج حججها. عرضٌ لا إذن.
    tool_guide: Vec<(String, String)>,
    /// مخطط وسائط كل أداة معروضة يُعلن محوّلها مخططًا (B1).
    tool_schemas: Vec<(String, serde_json::Value)>,
    /// هل ينقل مسار هذه المهمّة الأدوات أصيلًا؟ يُحسب مرة من التوجيه، فيبقى المُوجِّه بصيغة واحدة طوال المهمّة.
    native_route: std::sync::OnceLock<bool>,
    /// صور المهمّة (مكافأة Manus، 2026-10-19): مصدرها ومعرّف المهمّة. غيابها يعني محادثة نصّية كما كانت.
    images: Option<(Arc<dyn super::port::MissionImageSource>, String)>,
    /// قرار الصور لهذه المهمّة، يُحسب مرة بالتوجيه نفسه الذي يُرسل به النداء.
    image_route: std::sync::OnceLock<crate::p02::invocation::ImageRoute>,
    /// رفض الخادم عرض الأدوات الأصيل مرة: تكمل المهمّة بالعقد النصّي بلا محاولة أخرى.
    native_refused: std::sync::atomic::AtomicBool,
    /// W-2: نافذة النموذج المختار، تُحسب مرة بالتوجيه نفسه (لا تتغيّر أثناء المهمّة).
    window: std::sync::OnceLock<Option<u64>>,
    /// خطأ الردّ السابق لكل مهمّة، يُعرض مرة واحدة في المحاولة التالية ثم يُمحى.
    repair: std::sync::Mutex<std::collections::HashMap<String, String>>,
    /// مزوّد سياق إضافي (ذاكرة وملاحظات، Phase-05)، ومهمّته ومشروعها. غيابه يعني
    /// المُوجِّه كما أُغلق في Phase-04.
    context: Option<(Arc<dyn AgentContextProvider>, String, Option<String>)>,
    /// أهداف استنفد ردّها السابق سقف المخرجات في استدلال مخفي: نداؤها التالي بلا استدلال (مرة).
    reasoning_off: std::sync::Mutex<std::collections::HashSet<String>>,
    /// سقف المخرجات الفعلي لهذه المهمّة: سقف الربط، يُنصَّف بعد رفض 413 (2026-10-06).
    output_cap: std::sync::atomic::AtomicU32,
    /// ما يراجعه المراجِع لكل عقدة مراجعة (Phase-08)، يُقرأ في نداء المراجعة ثم يُمحى.
    review_inputs: std::sync::Mutex<std::collections::HashMap<String, ReviewInput>>,
    /// يُضغط السجلّ قبل الخطوة التالية: موجّه لم يتّسع في النافذة، أو خادم رفض الأدوات الأصيلة وفي السجلّ استدعاءات.
    thread_reset: std::sync::atomic::AtomicBool,
    /// المراجِع البعيد تعذّر في هذه المهمّة فراجع نموذج التنفيذ نفسه: لا تُسجَّل المراجعة مستقلّة.
    reviewer_fell_back: std::sync::atomic::AtomicBool,
    /// حقائق كل نداء منذ آخر طلب (خطة 2026-10-07، ADR-041): امتداد `chat` لكل نداء أُرسل.
    /// حقائق كل نداء بخيطه (G4): فرعان متوازيان لا يأخذ أحدهما حقائق الآخر.
    call_facts: std::sync::Mutex<Vec<(std::thread::ThreadId, crate::p03::port::CallFacts)>>,
}

impl Phase02AgentModel {
    pub fn new(
        invocations: Arc<InvocationService>,
        clock: RuntimeClock,
        session: impl Into<String>,
        binding: MissionModelBinding,
        mission_objective: impl Into<String>,
    ) -> Self {
        Self {
            invocations,
            clock,
            session: session.into(),
            binding,
            mission_objective: mission_objective.into(),
            run: None,
            offered_tools: Vec::new(),
            offered_skill: None,
            tool_guide: Vec::new(),
            tool_schemas: Vec::new(),
            native_route: std::sync::OnceLock::new(),
            images: None,
            image_route: std::sync::OnceLock::new(),
            native_refused: std::sync::atomic::AtomicBool::new(false),
            window: std::sync::OnceLock::new(),
            repair: std::sync::Mutex::new(std::collections::HashMap::new()),
            context: None,
            reasoning_off: std::sync::Mutex::new(std::collections::HashSet::new()),
            output_cap: std::sync::atomic::AtomicU32::new(u32::MAX),
            review_inputs: std::sync::Mutex::new(std::collections::HashMap::new()),
            thread_reset: std::sync::atomic::AtomicBool::new(false),
            reviewer_fell_back: std::sync::atomic::AtomicBool::new(false),
            call_facts: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// يربط مزوّد سياق إضافي. ما يعيده بيانات غير موثوقة تُسيَّج بوسمها، ولا يدخل
    /// تعليمة النظام أبدًا.
    pub fn with_context(mut self, provider: Arc<dyn AgentContextProvider>, mission_id: &str, project_id: Option<String>) -> Self {
        self.context = Some((provider, mission_id.to_string(), project_id));
        self
    }

    /// يربط مصدر صور المهمّة: تصل رسالة طلبها صورًا لنموذج يعلن الرؤية، أو ملاحظةً صريحة بأنها لم تُرسل.
    pub fn with_images(mut self, source: Arc<dyn super::port::MissionImageSource>, mission_id: &str) -> Self {
        self.images = Some((source, mission_id.to_string()));
        self
    }

    /// يضع صور المهمّة في آخر رسالة طلب (`[USER_REQUEST]`) من هذا النداء. نموذج يعلن الرؤية يأخذها أجزاءَ صورة مع سطر
    /// يسمّيها؛ غيره يأخذ سطرًا يقول `VISION_UNSUPPORTED_BY_SELECTED_MODEL` ولا صورة، فلا يدّعي رؤية ما لم يُرسل إليه.
    /// لا يغيّر التوجيه ولا يُحفظ في السجلّ: يُبنى في كل نداء من المرفقات نفسها، فتبقى بادئة المحادثة ثابتة.
    fn with_mission_images(&self, mut messages: Vec<ChatMessage>) -> Vec<ChatMessage> {
        use crate::p02::invocation::ImageRoute;
        let Some((source, mission_id)) = &self.images else { return messages };
        let Some(at) = messages.iter().rposition(|m| m.role == Role::User && m.text.starts_with("[USER_REQUEST]")) else { return messages };
        let images = source.images_for(mission_id);
        if images.is_empty() {
            return messages;
        }
        let route = self.image_route.get_or_init(|| self.invocations.image_route(&self.invoke_input(String::new(), None, String::new(), Vec::new(), None, 0.0, false, Vec::new())));
        let names: String = images.iter().map(|i| format!("- {}\n", i.path)).collect();
        let message = &mut messages[at];
        match route {
            ImageRoute::Vision { .. } => {
                use base64::Engine;
                message.text.push_str(&format!("\n[ATTACHED_IMAGES — POLARIS sent these files to you as images, in this order; describe only what you can see in them]\n{names}"));
                message.images = images
                    .iter()
                    .map(|i| polaris_host_providers::domain::ImagePart { media_type: i.media_type.clone(), data_base64: base64::engine::general_purpose::STANDARD.encode(&i.bytes) })
                    .collect();
            }
            ImageRoute::NoVision { model_id } => {
                message.text.push_str(&format!(
                    "\n[ATTACHED_IMAGES — VISION_UNSUPPORTED_BY_SELECTED_MODEL: the selected model ({model_id}) does not declare image input, so POLARIS did not send these images to you. Do not guess or describe their content. Tell the user plainly that you could not see them and that choosing a model that supports images will let you analyse them]\n{names}"
                ));
            }
            ImageRoute::NoRoute => {}
        }
        messages
    }

    /// نصّ طلب التسمية: الطلب نفسه، ومعه أسماء الصور المرفقة إن وُجدت. قِيس 2026-10-19 أن طلب «ما المكتوب في هذه الصورة؟» سُمّي
    /// «Text and shapes not visible in the provided image» لأن نداء التسمية لا يرى الصورة؛ يعرف الآن أنها أُرفقت فيسمّي الطلب لا رؤيتها.
    fn title_request(&self, objective: &str) -> String {
        let request: String = objective.chars().take(1_000).collect();
        let Some((source, mission_id)) = &self.images else { return request };
        let names: Vec<String> = source.images_for(mission_id).into_iter().map(|i| i.path.rsplit('/').next().unwrap_or_default().to_string()).collect();
        if names.is_empty() {
            return request;
        }
        format!("{request}\n\n(The user attached these images to the request: {}. Name the request; do not describe whether the images can be seen.)", names.join(", "))
    }

    /// يربط المحوّل بمقبض التشغيل، فيصير الإلغاء أثناء الطيران ممكنًا فعلًا.
    pub fn with_run(mut self, run: MissionRunHandle) -> Self {
        self.run = Some(run);
        self
    }

    /// يُعلن للنموذج مهارةً وأدواتها. القائمة تأتي من السجل لا من النموذج.
    pub fn offering(mut self, skill_id: Option<String>, tools: Vec<String>) -> Self {
        self.offered_skill = skill_id;
        self.offered_tools = tools;
        self
    }

    /// يضيف دليل الأدوات: معرّف ووصف لكل أداة معروضة. أداة خارج القائمة المعروضة لا تُذكر.
    pub fn with_tool_guide(mut self, guide: Vec<(String, String)>) -> Self {
        self.tool_guide = guide.into_iter().filter(|(id, _)| self.offered_tools.contains(id)).collect();
        self
    }

    /// يضيف مخططات وسائط الأدوات المعروضة. مخطط أداة خارج القائمة المعروضة لا يُحفظ.
    pub fn with_tool_schemas(mut self, schemas: Vec<(String, serde_json::Value)>) -> Self {
        self.tool_schemas = schemas.into_iter().filter(|(id, _)| self.offered_tools.contains(id)).collect();
        self
    }

    /// هل تُعرض أدوات هذه المهمّة أصيلًا؟ يلزم: أدوات معروضة بأسماء بروتوكول فريدة، وربط يسمح، ومسار ينقلها،
    /// وأن لا يكون الخادم قد رفض العرض. أيّ شرط ناقص يُبقي العقد النصّي كما كان.
    fn native_mode(&self) -> bool {
        if !self.binding.native_tools || self.offered_skill.is_none() || self.offered_tools.is_empty() {
            return false;
        }
        if self.native_refused.load(std::sync::atomic::Ordering::SeqCst) {
            return false;
        }
        let names: std::collections::BTreeSet<String> = self.offered_tools.iter().map(|t| protocol_name(t)).collect();
        if names.len() != self.offered_tools.len() || !names.iter().all(|n| is_protocol_tool_name(n)) {
            return false;
        }
        *self.native_route.get_or_init(|| self.invocations.carries_native_tools(&self.invoke_input(String::new(), None, String::new(), Vec::new(), None, 0.0, false, Vec::new())))
    }

    /// ينفّذ استدعاءً واحدًا ويعيد النصّ الخام مع الرموز المقيسة.
    /// كل فشل يُترجم إلى `ModelError` مغلق.
    /// جهد الاستدلال لنداء هدفٍ بعينه: بلا استدلال مرة واحدة بعد ردّ استنفد سقفه فيه.
    fn effort_for(&self, objective: &str) -> Option<ReasoningEffort> {
        if self.reasoning_off.lock().ok().is_some_and(|mut s| s.remove(objective)) {
            return Some(ReasoningEffort::None);
        }
        self.binding.reasoning_effort
    }

    fn call_with(&self, plan: PromptPlan, reasoning_effort: Option<ReasoningEffort>) -> Result<CallOutcome, ModelError> {
        self.call_sampled(plan, reasoning_effort, 0.0)
    }

    fn call_sampled(&self, plan: PromptPlan, reasoning_effort: Option<ReasoningEffort>, temperature: f64) -> Result<CallOutcome, ModelError> {
        self.call_shaped(plan, reasoning_effort, temperature, self.binding.structured_output == StructuredOutputMode::ContractInPromptOnly, true, Vec::new())
    }

    /// مدخل الاستدعاء لهذه المهمّة. يُبنى في مكان واحد ليحسب `native_mode` التوجيهَ نفسه الذي يُرسَل به النداء.
    #[allow(clippy::too_many_arguments)]
    fn invoke_input(
        &self,
        invocation_id: String,
        model_override: Option<&str>,
        system: String,
        messages: Vec<ChatMessage>,
        reasoning_effort: Option<ReasoningEffort>,
        temperature: f64,
        structured: bool,
        native_tools: Vec<ToolOffer>,
    ) -> InvokeInput {
        InvokeInput {
            native_tools,
            invocation_id,
            routing_mode: if model_override.is_some() { crate::p02::routing::RoutingMode::Manual } else { self.binding.routing_mode },
            model_id: model_override.map(str::to_string).or_else(|| self.binding.model_id.clone()),
            required_capabilities: self.binding.required_capabilities.clone(),
            project_id: self.binding.project_id.clone(),
            context_source_ids: self.binding.context_source_ids.clone(),
            messages,
            system_instruction: Some(system),
            // حتمية قدر ما يسمح المزوّد: المخرجات المهيكلة لا تحتاج تنوّعًا.
            temperature: Some(temperature),
            max_output_tokens: self.binding.max_output_tokens.map(|m| m.min(self.output_cap.load(std::sync::atomic::Ordering::SeqCst))),
            response_format: match self.binding.structured_output {
                StructuredOutputMode::ProviderJsonMode => ResponseFormat::Json,
                StructuredOutputMode::ContractInPromptOnly => ResponseFormat::Text,
            },
            timeout_ms: self.binding.timeout_ms,
            idle_timeout_ms: self.binding.idle_timeout_ms,
            fit_output_to_window: true,
            // DEF-10: يُرفع السقف بحسب النموذج ما لم يكن المزوّد قد رفض حجم الطلب (413) فنُصِّف السقف لهذه المهمّة.
            scale_output_to_model: self.output_cap.load(std::sync::atomic::Ordering::SeqCst) == u32::MAX,
            reasoning_effort,
            // Phase-08 (قِيس: ردود JSON مكسورة البنية أوقفت مهامّ كاملة): حيث يُعلن النموذج مخرجات
            // مهيكلة يضمن المزوّد صحّة بناء JSON؛ العقد نفسه يبقى في المُوجِّه ويُتحقَّق منه عندنا.
            prefer_structured_output: structured,
        }
    }

    fn call_shaped(
        &self,
        plan: PromptPlan,
        reasoning_effort: Option<ReasoningEffort>,
        temperature: f64,
        structured: bool,
        expects_json: bool,
        native_tools: Vec<ToolOffer>,
    ) -> Result<CallOutcome, ModelError> {
        let messages = plan.messages().into_iter().map(|(role, text)| ChatMessage::text(role, text)).collect();
        self.call_raw(plan.system_instruction(), messages, reasoning_effort, temperature, structured, expects_json, native_tools, None, false)
    }

    #[allow(clippy::too_many_arguments)]
    fn call_raw(
        &self,
        system: String,
        messages: Vec<ChatMessage>,
        reasoning_effort: Option<ReasoningEffort>,
        temperature: f64,
        structured: bool,
        expects_json: bool,
        native_tools: Vec<ToolOffer>,
        model_override: Option<&str>,
        cut_calls_to_loop: bool,
    ) -> Result<CallOutcome, ModelError> {
        // الإلغاء يُفحص قبل الحجز: نداء يبدأ بعد «قف» إنفاقٌ غير مأذون.
        if self.run.as_ref().is_some_and(MissionRunHandle::is_cancelled) {
            return Err(ModelError::Cancelled);
        }
        let invocation_id = self.clock.id();
        if let Some(run) = &self.run {
            run.note_invocation(&invocation_id);
        }
        let offered = !native_tools.is_empty();
        let input = self.invoke_input(invocation_id.clone(), model_override, system, messages, reasoning_effort, temperature, structured, native_tools);
        let result = self.invocations.invoke(input, &self.session);
        if let Some(run) = &self.run {
            run.forget_invocation(&invocation_id);
        }
        let result = result.map_err(|e| ModelError::NoModel(format!("phase-02 invocation refused: {e:?}")))?;
        // حقيقة النداء كما قاسها المسار: نموذجه ومزوّده ورموزه وزمنه وحالته. نداء رفضه التوجيه لم يُرسل.
        if let Ok(mut facts) = self.call_facts.lock() {
            facts.push((std::thread::current().id(), crate::p03::port::CallFacts {
                invocation_id: invocation_id.clone(),
                model_id: result.routing.model_id.clone(),
                provider_id: result.routing.provider_id.clone(),
                input_tokens: result.usage.as_ref().and_then(|u| u.input_tokens.value),
                output_tokens: result.usage.as_ref().and_then(|u| u.output_tokens.value),
                latency_ms: Some(result.timing.total.value),
                status: match result.status {
                    InvokeStatus::Completed => "OK",
                    InvokeStatus::Cancelled => "CANCELLED",
                    InvokeStatus::Denied => "DENIED",
                    InvokeStatus::Failed | InvokeStatus::TimedOut => "ERROR",
                },
                reason: result.error.as_ref().map(|e| format!("{:?}", e.code).chars().take(60).collect()),
            }));
        }

        match result.status {
            InvokeStatus::Completed => {}
            InvokeStatus::Cancelled => return Err(ModelError::Cancelled),
            // رفض التوجيه أو بوابة الخروج ليس عيب مخرجات: يُبلَّغ كما هو.
            InvokeStatus::Denied if result.routing.reason_codes.contains(&crate::p02::routing::RoutingReason::ContextTooLarge) => {
                // المُوجِّه لا يتّسع في نافذة النموذج: عيب حجم يُصلَح مرة بصياغة أقصر، لا «لا نموذج».
                return Err(ModelError::InvalidOutput(format!("{CONTEXT_TOO_LARGE}: the prompt does not fit the model's context window")));
            }
            InvokeStatus::Denied => {
                // السبب يُسمّى كما قرّره التوجيه أو بوابة الخروج (قِيس 2026-10-06: نموذج Groq اختاره المستخدم رُفض لأن تفضيل
                // الموقع «محلي فقط»، والرسالة قالت «DENIED» وحده فلم يُعرف السبب). الرمز الأول يقرؤه العارض جملةً للمستخدم.
                let routing: Vec<String> = result
                    .routing
                    .reason_codes
                    .iter()
                    .filter_map(|r| serde_json::to_value(r).ok().and_then(|v| v.as_str().map(str::to_string)))
                    .collect();
                let reason = match (routing.first(), result.error.map(|e| format!("{:?}", e.code))) {
                    (Some(_), _) if result.routing.decision == crate::p02::routing::Decision::Denied => routing.join(","),
                    (_, Some(code)) => code,
                    _ => serde_json::to_value(result.egress.reason).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_else(|| "DENIED".into()),
                };
                return Err(ModelError::NoModel(format!("invocation denied: {reason}")));
            }
            // إخفاق المزوّد العابر ليس عيب مخرجات (Phase-08): يعود صنفًا مستقلًّا، فيُعاد النداء بعد
            // انتظار محدود بدل «إصلاح JSON» لردّ لم يصل أصلًا.
            InvokeStatus::TimedOut => return Err(ModelError::Transient("PROVIDER_TIMEOUT".into())),
            InvokeStatus::Failed => {
                let code = result.error.map(|e| e.code);
                let reason = code.map(|c| format!("{c:?}")).unwrap_or_else(|| "FAILED".into());
                // 413: الطلب أكبر مما يقبله المزوّد الآن (قِيس على Groq 2026-10-06: حدّ الرموز في الدقيقة يحسب سقف المخرجات
                // المطلوب مع المدخلات). ليس رفضًا للأدوات ولا عيب مخرجات: يُنصَّف سقف المخرجات لهذه المهمّة ويُعاد النداء.
                if result.http_status == Some(413) {
                    // السقف الفعلي الآن: سقف الربط ما لم يُنصَّف قبل (البداية u32::MAX تعني «لم يُنصَّف»).
                    let current = self.output_cap.load(std::sync::atomic::Ordering::SeqCst).min(self.binding.max_output_tokens.unwrap_or(4_096));
                    if current > MIN_OUTPUT_CAP {
                        self.output_cap.store((current / 2).max(MIN_OUTPUT_CAP), std::sync::atomic::Ordering::SeqCst);
                        return Err(ModelError::Transient("REQUEST_TOO_LARGE".into()));
                    }
                    return Err(ModelError::InvalidOutput(format!("{CONTEXT_TOO_LARGE}: the provider refused the request size (http 413)")));
                }
                // 402 (قِيس 2026-11-13 على OpenRouter): الرصيد لا يكفي سقف المخرجات المطلوب. إن كان ما يكفيه الرصيد حجمًا
                // نافعًا يُخفَّض السقف إليه ويُعاد النداء؛ وإلا تتوقّف المهمّة بسبب واضح (الرصيد) لا «مخرجات غير صالحة».
                if result.http_status == Some(402) {
                    let diagnostic = result.diagnostic.as_deref().unwrap_or("");
                    let (requested, affordable) = credit_numbers(diagnostic);
                    let current = self.output_cap.load(std::sync::atomic::Ordering::SeqCst).min(self.binding.max_output_tokens.unwrap_or(4_096));
                    if let Some(afford) = affordable.filter(|a| *a >= MIN_OUTPUT_CAP && *a < current) {
                        // هامش 5٪: تقدير المزوّد للرصيد يتغيّر بين النداءين.
                        self.output_cap.store((afford - afford / 20).max(MIN_OUTPUT_CAP), std::sync::atomic::Ordering::SeqCst);
                        return Err(ModelError::Transient(CREDIT_LIMITED.into()));
                    }
                    return Err(ModelError::Transient(format!(
                        "{CREDIT_EXHAUSTED}:{}:{}",
                        requested.unwrap_or(current),
                        affordable.map(|a| a.to_string()).unwrap_or_else(|| "0".into())
                    )));
                }
                // تحديد المعدّل: يُعاد بعد المهلة التي قالها المزوّد، لا بجدول ثابت (Groq يرسل retry-after).
                if code == Some(crate::p02::invocation::result::OutcomeCode::RateLimited) {
                    return Err(ModelError::Transient(match result.retry_after_ms {
                        Some(ms) => format!("{RATE_LIMITED}:{ms}"),
                        None => RATE_LIMITED.to_string(),
                    }));
                }
                // خادم رفض عرض الأدوات الأصيل نفسه (طلب غير صالح أو قدرة غير مدعومة): تكمل المهمّة بالعقد النصّي.
                // يُعاد النداء بوصفه عابرًا مرة، فيُبنى مُوجِّهه من جديد بالوضع النصّي. الرفض يبقى في سجلّ الاستدعاء.
                // منذ 2026-10-06: رفض 400 أو 422 قبل البثّ يسمّي الأدوات وحده يُطفئ الأدوات الأصيلة. خطأ داخل البثّ (بلا حالة HTTP)
                // عيب في ردّ النموذج لا رفض للأدوات (قِيس على Groq: خطأ بثّ 400 أطفأها، فاستدعى النموذج الأدوات في الصيغة النصّية
                // فرُفض كل ردّ «Tool choice is none, but model called a tool» حتى توقّفت المهمّة).
                let names_tools = result.diagnostic.as_deref().is_some_and(|d| {
                    let d = d.to_ascii_lowercase();
                    d.contains("tool") || d.contains("function")
                });
                let refusal = match code {
                    Some(crate::p02::invocation::result::OutcomeCode::UnsupportedCapability) => true,
                    Some(crate::p02::invocation::result::OutcomeCode::InvalidRequest) => matches!(result.http_status, Some(400 | 422)) && names_tools,
                    _ => false,
                };
                if offered && result.native_tools_offered && refusal {
                    self.native_refused.store(true, std::sync::atomic::Ordering::SeqCst);
                    // سجلّ المحادثة يحمل استدعاءات أصيلة سابقة قد يرفضها الخادم نفسه: يُضغط قبل الخطوة التالية.
                    self.thread_reset.store(true, std::sync::atomic::Ordering::SeqCst);
                    return Err(ModelError::Transient(format!("NATIVE_TOOLS_REFUSED: {reason}")));
                }
                if code.is_some_and(is_transient) {
                    return Err(ModelError::Transient(reason));
                }
                // ردّ رفضه المزوّد لعيب فيه (اسم أداة خاطئ مثلًا، قِيس على Groq 2026-10-06): التشخيص المنقّح يُرى ليُصلَح.
                let in_stream = result.http_status.is_none() && code == Some(crate::p02::invocation::result::OutcomeCode::InvalidRequest);
                let detail = result.diagnostic.filter(|_| in_stream || code == Some(crate::p02::invocation::result::OutcomeCode::ProviderResponseInvalid));
                return Err(ModelError::InvalidOutput(match detail {
                    Some(detail) => format!("invocation did not complete: {reason}: {detail}"),
                    None => format!("invocation did not complete: {reason}"),
                }));
            }
        }
        let output = result.output.ok_or_else(|| ModelError::InvalidOutput("the provider returned no output".into()))?;
        // ردّ انتهى بالطول بلا محتوى ظاهر: السقف استُهلك في استدلال مخفي (قِيس في Phase-08). يُعلن
        // صنفه، فيكون الإصلاح الواحد المحدود بلا استدلال بدل تكرار الطلب نفسه.
        // R-37: في حلقة الوكيل وحدها (`cut_calls_to_loop`)، ردّ فيه استدعاءات وانتهى بالطول لا يُرفض هنا: يعود معلَّمًا، فتعرف الحلقة أن
        // الوسائط قد تكون مبتورة وتخبر الوكيل. مسار الرسم يبقى كما كان (مراجعة finecomb 2026-10-14: تعميمه كان يمرّر وسائط مبتورة إليه).
        let finished_by_length = result.finish_reason == Some(FinishReason::Length);
        if !(cut_calls_to_loop && !result.tool_calls.is_empty()) {
            if let Some(detail) = cut_at_limit(finished_by_length, &output.text, expects_json) {
                return Err(ModelError::InvalidOutput(format!("{OUTPUT_BUDGET_EXHAUSTED}: {detail}")));
            }
        }
        // الرموز تُؤخذ من تقرير المزوّد وحده. حين لا يُبلّغ، تبقى صفرًا صراحةً:
        // رقم مُقدَّر هنا يصير إنفاقًا وهميًّا في دفتر الميزانية.
        let (input_tokens, cached_input_tokens, output_tokens) = match result.usage {
            Some(usage) => (usage.input_tokens.value.unwrap_or(0), usage.cached_input_tokens.unwrap_or(0), usage.output_tokens.value.unwrap_or(0)),
            None => (0, 0, 0),
        };
        Ok(CallOutcome { text: output.text, input_tokens, cached_input_tokens, output_tokens, tool_calls: result.tool_calls, reasoning: result.reasoning, finished_by_length })
    }

    fn base_plan(&self, role: AgentRole, role_instruction: &str, output_contract: &str) -> PromptPlan {
        PromptPlan::new()
            .with(PromptRole::SystemPolicy, AGENT_SYSTEM_POLICY)
            .with(
                PromptRole::RoleInstruction,
                format!("Your role for this task is {}. {}", role.as_str(), role_instruction),
            )
            .with(PromptRole::OutputContract, output_contract)
            .with(PromptRole::MissionObjective, self.mission_objective.clone())
    }
}

/// يستخرج أول كائن JSON من نصّ قد يكون مُسيَّجًا. لا يُحلَّل نثر إلى تحكّم: ما
/// يُستخرج يُفكَّك بصرامة بعدها، وأي انحراف عن الشكل يُرفض.
fn extract_json(text: &str) -> Result<&str, ModelError> {
    let trimmed = text.trim();
    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        return Ok(trimmed);
    }
    // سياج شائع: ```json ... ```
    if let Some(start) = trimmed.find("```") {
        let after = &trimmed[start + 3..];
        let after = after.strip_prefix("json").unwrap_or(after);
        if let Some(end) = after.find("```") {
            let inner = after[..end].trim();
            if inner.starts_with('{') && inner.ends_with('}') {
                return Ok(inner);
            }
        }
    }
    match (trimmed.find('{'), trimmed.rfind('}')) {
        (Some(a), Some(b)) if b > a => Ok(&trimmed[a..=b]),
        _ => Err(ModelError::InvalidOutput("the output contains no JSON object".into())),
    }
}

/// نصّ عقد الأدوات، أو لا شيء حين لا أداة متاحة. الصمت هنا مقصود: عرض أداة غير
/// موجودة يدعو النموذج إلى اختراع اسم، ثم يُرفض الاسم، فيضيع نداء بلا سبب مفهوم.
///
/// دالّة حرّة لا طريقة: هذا نصّ يُبنى من قائمتين، ويُختبر بلا بناء مسار استدعاء كامل.
pub fn tool_contract_for(skill: Option<&str>, tools: &[String]) -> Option<String> {
    let skill = skill?;
    if tools.is_empty() {
        return None;
    }
    Some(format!(
        concat!(
            "You may propose tool calls inside the JSON object, under \"tools\": ",
            r#"[{{"skill_id":"{skill}","tool_id":"<one of the identifiers listed below>","arguments":{{}},"#,
            r#""reason":"<why this call is needed>","expected_effect":["READ_LOCAL|WRITE_LOCAL|NETWORK_EGRESS|DATABASE_READ|DATABASE_WRITE|LOCAL_COMPUTE|EXTERNAL_SIDE_EFFECT|WORKSPACE_READ|WORKSPACE_WRITE|SANDBOXED_EXECUTION"],"#,
            r#""expected_output":"<what you expect back>"}}]. "#,
            "The only tool identifiers that exist are: {tools}. ",
            "An identifier outside that list is refused; you cannot create a tool. ",
            "Proposing a tool does not run it: a trusted runtime decides, and a tool that changes anything waits for a human decision. ",
            "Set \"continue\": true in the same JSON object when you need to see the results of your tool calls before you finish; ",
            "you will then receive them and can propose more calls or finish with \"tools\": []. ",
            "A file or result exists only when a tool call whose result you have seen produced it; never report one you have not seen.",
        ),
        skill = skill,
        tools = tools.join(", ")
    ))
}

/// اسم أداة بصيغة البروتوكول: كل محرف خارج `[A-Za-z0-9_-]` يصير `_`، بسقف 64. الخريطة العكسية من القائمة المعروضة.
pub fn protocol_name(tool_id: &str) -> String {
    tool_id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).take(64).collect()
}

/// مقتطف محدود من الردّ حول موضع خطأ التحليل (Phase-08): يرى النموذج في ملاحظة الإصلاح أين
/// انكسر ردّه بالضبط، ويبقى للتشخيص في سبب إخفاق المهمّة. مخرجات وكيل، بسقف 60 محرفًا، بلا محارف تحكّم.
fn excerpt_at(json: &str, line: usize, column: usize) -> String {
    let Some(text_line) = json.lines().nth(line.saturating_sub(1)) else { return String::new() };
    let chars: Vec<char> = text_line.chars().collect();
    if chars.is_empty() {
        return String::new();
    }
    let at = column.saturating_sub(1).min(chars.len() - 1);
    let from = at.saturating_sub(40);
    let to = (at + 20).min(chars.len());
    let snippet: String = chars[from..to].iter().map(|c| if c.is_control() { ' ' } else { *c }).collect();
    format!(" near «{snippet}» (the error is at «{}»)", chars[at])
}

fn parse<T: for<'de> Deserialize<'de>>(text: &str) -> Result<T, ModelError> {
    let json = extract_json(text)?;
    match serde_json::from_str::<T>(json) {
        Ok(v) => Ok(v),
        // سطر جديد حرفيّ داخل نصّ JSON خطأ شائع في النماذج المحلية؛ يُهرَّب داخل النصوص وحدها
        // ثم يُعاد التحليل بالعقد نفسه. لا حقل يُضاف ولا يُحذف.
        Err(first) => serde_json::from_str::<T>(&escape_raw_controls(json))
            // فاصلة زائدة قبل قوس إغلاق خطأ شائع آخر؛ إزالتها لا تضيف حقلًا ولا تحذفه.
            .or_else(|_| serde_json::from_str::<T>(&strip_trailing_commas(&escape_raw_controls(json))))
            // علامة تنصيص داخل نصّ لم تُهرَّب (شيفرة داخل JSON): تُهرَّب حين لا يليها ما يُنهي قيمة.
            .or_else(|_| serde_json::from_str::<T>(&strip_trailing_commas(&escape_stray_quotes(&escape_raw_controls(json)))))
            // هروب غير صالح داخل نصّ (شيفرة تعابير نمطية: \s و\d و\.): تُضاعَف الشرطة المائلة.
            .or_else(|_| serde_json::from_str::<T>(&strip_trailing_commas(&escape_stray_quotes(&fix_invalid_escapes(&escape_raw_controls(json))))))
            // فاصلة ناقصة بين قيمتين متجاورتين (صفوف جدول): تُدرج خارج النصوص وحدها.
            .or_else(|_| serde_json::from_str::<T>(&insert_missing_commas(&strip_trailing_commas(&escape_raw_controls(json)))))
            .or_else(|_| serde_json::from_str::<T>(&insert_missing_commas(&strip_trailing_commas(&escape_stray_quotes(&fix_invalid_escapes(&escape_raw_controls(json)))))))
            // أقواس إغلاق معكوسة الترتيب في سلسلة واحدة: يُعاد ترتيبها بحسب المكدّس.
            .or_else(|_| serde_json::from_str::<T>(&reorder_closer_runs(&insert_missing_commas(&strip_trailing_commas(&escape_raw_controls(json))))))
            .map_err(|_| ModelError::InvalidOutput(format!("output does not match its contract: {first}{}", excerpt_at(json, first.line(), first.column())))),
    }
}

/// يهرّب علامة تنصيص داخل نصّ JSON لا يليها (بعد المسافات) ما يُنهي قيمة نصّية: فاصلة أو قوس
/// إغلاق أو نقطتان. إصلاح تقديري يُجرَّب فقط بعد فشل التحليل الصارم، والناتج يمرّ بالعقد المغلق نفسه.
fn escape_stray_quotes(json: &str) -> String {
    let chars: Vec<char> = json.chars().collect();
    let mut out = String::with_capacity(json.len() + 16);
    let (mut in_string, mut escaped) = (false, false);
    for (i, &c) in chars.iter().enumerate() {
        if !in_string {
            if c == '"' {
                in_string = true;
            }
            out.push(c);
            continue;
        }
        if escaped {
            escaped = false;
            out.push(c);
            continue;
        }
        match c {
            '\\' => {
                escaped = true;
                out.push(c);
            }
            '"' => {
                let rest: Vec<char> = chars[i + 1..].iter().copied().filter(|n| !n.is_whitespace()).take(2).collect();
                // نهاية حقيقية: يليها إغلاق أو نقطتان، أو فاصلة يليها مفتاح أو قيمة مركّبة.
                let ends = match rest.first() {
                    None | Some('}') | Some(']') | Some(':') => true,
                    Some(',') => matches!(rest.get(1), Some('"') | Some('{') | Some('[')),
                    _ => false,
                };
                if ends {
                    in_string = false;
                    out.push(c);
                } else {
                    out.push_str("\\\"");
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// يضاعف الشرطة المائلة أمام محرف لا يجوز هروبه في JSON، داخل النصوص وحدها.
fn fix_invalid_escapes(json: &str) -> String {
    let chars: Vec<char> = json.chars().collect();
    let mut out = String::with_capacity(json.len() + 16);
    let mut in_string = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if !in_string {
            if c == '"' {
                in_string = true;
            }
            out.push(c);
            i += 1;
            continue;
        }
        if c == '\\' {
            match chars.get(i + 1) {
                Some(n) if matches!(n, '"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't' | 'u') => {
                    out.push(c);
                    out.push(*n);
                    i += 2;
                }
                _ => {
                    out.push_str("\\\\");
                    i += 1;
                }
            }
            continue;
        }
        if c == '"' {
            in_string = false;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// يزيل الفواصل الزائدة قبل `}` أو `]` خارج النصوص وحدها.
/// يعيد ترتيب سلسلة أقواس إغلاق متتالية خارج النصوص حين يكون ترتيبها معكوسًا (`}}]}` بدل `}]}}`):
/// قِيس في Phase-08 (B20: جدول داخل كتل مستند). يُصلح السلسلة فقط إن كانت بعدد الأقواس ونوعها نفسه
/// الذي يتطلّبه المكدّس؛ لا قوس يُضاف ولا يُحذف، ولا حقل يُمسّ.
fn reorder_closer_runs(json: &str) -> String {
    let chars: Vec<char> = json.chars().collect();
    let mut out = String::with_capacity(json.len());
    let mut stack: Vec<char> = Vec::new();
    let (mut in_string, mut escaped) = (false, false);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if in_string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            out.push(c);
            i += 1;
            continue;
        }
        match c {
            '"' => {
                in_string = true;
                out.push(c);
                i += 1;
            }
            '{' | '[' => {
                stack.push(if c == '{' { '}' } else { ']' });
                out.push(c);
                i += 1;
            }
            '}' | ']' => {
                // سلسلة الإغلاق كاملة (المسافات بينها لا تُحسب).
                let mut run = Vec::new();
                let mut j = i;
                while j < chars.len() && (matches!(chars[j], '}' | ']') || chars[j].is_whitespace()) {
                    if !chars[j].is_whitespace() {
                        run.push(chars[j]);
                    }
                    j += 1;
                }
                let needed: Vec<char> = stack.iter().rev().take(run.len()).copied().collect();
                let same_counts = needed.len() == run.len()
                    && needed.iter().filter(|x| **x == '}').count() == run.iter().filter(|x| **x == '}').count();
                let chosen = if run != needed && same_counts { needed } else { run };
                for closer in chosen {
                    if stack.last() == Some(&closer) {
                        stack.pop();
                    }
                    out.push(closer);
                }
                i = j;
            }
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// يُدرج فاصلة ناقصة بين قيمتين متجاورتين خارج النصوص (`] [` أو `"a" "b"` أو `} {`): خطأ «expected `,`
/// or `]`» قِيس في Phase-08 (B20: جدول Word). لا يضيف حقلًا ولا يحذفه؛ ما داخل النصوص لا يُمسّ.
fn insert_missing_commas(json: &str) -> String {
    let mut out = String::with_capacity(json.len() + 8);
    let (mut in_string, mut escaped) = (false, false);
    // آخر محرف ذي معنى خارج النصوص: هل انتهت عنده قيمة؟
    let mut value_ended = false;
    for c in json.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
                value_ended = true;
            }
            out.push(c);
            continue;
        }
        if c.is_whitespace() {
            out.push(c);
            continue;
        }
        if matches!(c, '"' | '[' | '{') && value_ended {
            out.push(',');
        }
        if c == '"' {
            in_string = true;
            value_ended = false;
        } else {
            value_ended = matches!(c, ']' | '}') || c.is_ascii_alphanumeric() || c == '.';
        }
        out.push(c);
    }
    out
}

fn strip_trailing_commas(json: &str) -> String {
    let chars: Vec<char> = json.chars().collect();
    let mut out = String::with_capacity(json.len());
    let (mut in_string, mut escaped) = (false, false);
    for (i, &c) in chars.iter().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            out.push(c);
            continue;
        }
        if c == '"' {
            in_string = true;
        }
        if c == ',' {
            let next = chars[i + 1..].iter().find(|n| !n.is_whitespace());
            if matches!(next, Some('}') | Some(']')) {
                continue;
            }
        }
        out.push(c);
    }
    out
}

/// يهرّب محارف التحكّم الحرفية (سطر جديد، رجوع، جدولة) الواقعة داخل نصوص JSON فقط.
fn escape_raw_controls(json: &str) -> String {
    let mut out = String::with_capacity(json.len() + 16);
    let (mut in_string, mut escaped) = (false, false);
    for c in json.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            } else if c == '\n' {
                out.push_str("\\n");
                continue;
            } else if c == '\r' {
                out.push_str("\\r");
                continue;
            } else if c == '\t' {
                out.push_str("\\t");
                continue;
            }
        } else if c == '"' {
            in_string = true;
        }
        out.push(c);
    }
    out
}

// ——— عقود المخرجات. مُحكمة: حقل غير مُعلن يُرفض، فلا يتسلّل معنى غير متفق عليه.

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReviewResultDto {
    verdict: ReviewVerdict,
    #[serde(default)]
    notes: String,
}

const REVIEW_CONTRACT: &str = concat!(
    "Reply with one JSON object and nothing else: ",
    r#"{"verdict":"ACCEPT|REVISE|REJECT|BLOCKED","notes":"<the specific reason, one short paragraph>"}. "#,
    "A bare approval with no reason is not a review. Judge only what the input shows."
);

impl Phase02AgentModel {
}

impl Phase02AgentModel {

    // ——— سجلّ محادثة المهمّة (خطة 2026-10-06، C2). كل خطوة تمدّ ما قبلها؛ انظر `thread.rs` لسبب ذلك وحدوده.

}

impl AgentModel for Phase02AgentModel {

    fn review(&self, role: AgentRole, target_task: &str) -> Result<ReviewResult, ModelError> {
        let input = self.review_inputs.lock().ok().and_then(|mut m| m.remove(target_task));
        let mut plan = self.base_plan(role, "Review the work described below against what the task required.", REVIEW_CONTRACT);
        // إصلاح واحد بعد ردّ مشوّه: يسمّي العيب ويطلب كائن الحكم وحده، بإيجاز.
        if let Some(detail) = self.repair.lock().ok().and_then(|mut m| m.remove(target_task)) {
            plan = plan.with(
                PromptRole::OutputContract,
                format!("Your previous review reply was not usable ({detail}). Reply with the JSON verdict object only, with a short reason, and no other text."),
            );
        }
        let plan = with_review_input(plan, input, target_task);
        // جهد الاستدلال كالتنفيذ: بعد ردّ استنفد سقفه في استدلال مخفي يُعاد بلا استدلال.
        let call = match self.binding.review_model_id.as_deref() {
            // المراجِع المستقلّ (E6): الموجّه نفسه، على نموذجه هو، بتوجيه يدوي يمرّ ببوابة الخروج كأي نداء.
            Some(reviewer) => {
                let messages = plan.messages().into_iter().map(|(role, text)| ChatMessage::text(role, text)).collect();
                match self.call_raw(plan.system_instruction(), messages, self.effort_for(target_task), 0.0, self.binding.structured_output == StructuredOutputMode::ContractInPromptOnly, true, Vec::new(), Some(reviewer), false) {
                    Ok(call) => call,
                    // المراجِع المستقلّ تعذّر (حدّ معدّل، أو لم يُوجَّه، أو انقطع): يراجع نموذج التنفيذ نفسه، وتُسجَّل المراجعة
                    // «بالنموذج نفسه». قِيس 2026-10-06: مهمّة على نموذج محلي كتبت ملفّها وشغّلت أمرها ثم حُجبت لأن المراجِع
                    // البعيد ردّ 429 بحدّ يومي.
                    Err(ModelError::Transient(_)) | Err(ModelError::NoModel(_)) => {
                        self.reviewer_fell_back.store(true, std::sync::atomic::Ordering::SeqCst);
                        self.call_with(plan, self.effort_for(target_task))?
                    }
                    Err(other) => return Err(other),
                }
            }
            None => self.call_with(plan, self.effort_for(target_task))?,
        };
        let dto: ReviewResultDto = parse(&call.text)?;
        Ok(ReviewResult { verdict: dto.verdict, notes: dto.notes, input_tokens: call.input_tokens, output_tokens: call.output_tokens })
    }

    fn reviews_independently(&self) -> bool {
        self.binding.review_model_id.is_some() && !self.reviewer_fell_back.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn parallel_first_calls(&self) -> usize {
        self.binding.parallel_steps.clamp(1, 3)
    }

    fn note_review_input(&self, review_task: &str, input: &ReviewInput) {
        if let Ok(mut map) = self.review_inputs.lock() {
            map.insert(review_task.to_string(), input.clone());
        }
    }

    fn input_token_budget(&self) -> Option<u64> {
        // التوجيه يرفض حين لا يتّسع المُوجِّه مع أدنى مخرجات يقبلها (`MIN_FITTED_OUTPUT_TOKENS`) وهامشه 64.
        let window = *self.window.get_or_init(|| self.invocations.context_window(&self.invoke_input(String::new(), None, String::new(), Vec::new(), None, 0.0, false, Vec::new())));
        window.map(|w| w.saturating_sub(crate::p02::invocation::service::MIN_FITTED_OUTPUT_TOKENS + 64))
    }

    fn loop_mode(&self) -> super::agent_loop::LoopMode {
        if self.native_mode() { super::agent_loop::LoopMode::Native } else { super::agent_loop::LoopMode::Text }
    }

    /// ردّ واحد في حلقة الوكيل (ADR-039). الأدوات تُنقل أصيلةً حين يحملها المسار، وإلا تُقرأ من الوضع النصّي. التوجيه
    /// والبوابة والميزانية والإلغاء هي نفسها لكل نداء. جهد الاستدلال من الربط (منخفض افتراضًا).
    fn loop_turn(
        &self,
        system: &str,
        messages: &[polaris_host_providers::domain::ChatMessage],
        tools: &[ToolOffer],
    ) -> Result<super::port::LoopTurn, ModelError> {
        let native = self.native_mode();
        let offers = if native { tools.to_vec() } else { Vec::new() };
        let messages = self.with_mission_images(messages.to_vec());
        let call = self.call_raw(system.to_string(), messages, self.binding.reasoning_effort, 0.3, false, false, offers, None, true)?;
        let (text, tool_calls) = if native {
            (call.text, call.tool_calls)
        } else {
            let visible = strip_reasoning(&call.text);
            match super::agent_loop::parse_text_calls(&visible) {
                Some(calls) => (String::new(), calls),
                // محاولة استدعاء لا تُقرأ لا تُعرض جوابًا نهائيًّا (قِيس 2026-11-15: JSON خام أمام المستخدم والمهمّة «مكتملة»).
                None if super::agent_loop::looks_like_text_call(&visible) => {
                    return Err(ModelError::InvalidOutput(format!(
                        "{}: the reply tried to call a tool but its JSON could not be read; send the call again as one complete JSON object",
                        super::agent_loop::MALFORMED_TEXT_CALL
                    )));
                }
                None => (call.text, Vec::new()),
            }
        };
        Ok(super::port::LoopTurn { text, tool_calls, reasoning: call.reasoning, input_tokens: call.input_tokens, cached_input_tokens: call.cached_input_tokens, output_tokens: call.output_tokens, cut_at_limit: call.finished_by_length })
    }

    fn loop_context(&self, objective: &str) -> Vec<(String, String)> {
        let Some((provider, mission_id, project_id)) = &self.context else {
            return Vec::new();
        };
        let request = AgentContextRequest { mission_id, project_id: project_id.as_deref(), task_objective: objective };
        provider
            .blocks_for(&request)
            .into_iter()
            .filter(|b| !b.text.trim().is_empty())
            .map(|b| {
                let label = match b.kind {
                    AgentContextKind::Memory => PromptRole::MemoryContext.as_str(),
                    AgentContextKind::Observation => PromptRole::ObservedContent.as_str(),
                };
                (label.to_string(), b.text)
            })
            .collect()
    }

    fn take_call_facts(&self) -> Vec<crate::p03::port::CallFacts> {
        self.call_facts.lock().map(|mut f| std::mem::take(&mut *f).into_iter().map(|(_, fact)| fact).collect()).unwrap_or_default()
    }

    fn take_thread_call_facts(&self) -> Vec<crate::p03::port::CallFacts> {
        let me = std::thread::current().id();
        self.call_facts
            .lock()
            .map(|mut f| {
                let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut *f).into_iter().partition(|(thread, _)| *thread == me);
                *f = rest;
                mine.into_iter().map(|(_, fact)| fact).collect()
            })
            .unwrap_or_default()
    }

    fn loop_title(&self, objective: &str) -> Option<(String, u64, u64)> {
        let plan = PromptPlan::new()
            .with(PromptRole::SystemPolicy, "You name conversations. Reply with a 2 to 6 word title for the user's request, in the language of the request, and nothing else. No quotes, no trailing period.")
            .with(PromptRole::UserInstruction, self.title_request(objective));
        let call = self.call_raw(plan.system_instruction(), plan.messages().into_iter().map(|(r, t)| ChatMessage::text(r, t)).collect(), Some(ReasoningEffort::None), 0.2, false, false, Vec::new(), None, false).ok()?;
        clean_title(&strip_reasoning(&call.text)).map(|t| (t, call.input_tokens, call.output_tokens))
    }

}

/// مدخل المراجعة في موجّهها (Phase-08): هدف عقدتها، وتقارير المهامّ التي تراجعها (ملخّص وكيل غير محقَّق، وحالات أدوات
/// مقيسة)، والملفات الموجودة. يتقاسمه المساران.
fn with_review_input(plan: PromptPlan, input: Option<ReviewInput>, target_task: &str) -> PromptPlan {
    match input {
        Some(input) => {
            let mut plan = plan.with(PromptRole::TaskObjective, format!("Review objective: {}", input.objective));
            if input.work.is_empty() {
                plan = plan.with(PromptRole::TaskObjective, "No earlier task reported any work to review. Say so; do not accept work you cannot see.");
            } else {
                let mut text = String::from("WORK TO REVIEW (agent output, unverified; tool statuses were measured by POLARIS; files exist only if AVAILABLE FILES lists them):\n");
                for report in &input.work {
                    text.push_str(&clip(report, 4_000));
                }
                plan = plan.with(PromptRole::UntrustedContent, clip(&text, 10_000));
            }
            if !input.files.is_empty() {
                plan = plan.with(PromptRole::UntrustedContent, format!("AVAILABLE FILES in the mission workspace: {}", clip(&input.files.join(", "), 2_000)));
            }
            plan
        }
        None => plan.with(PromptRole::TaskObjective, format!("Review the output of task {target_task}")),
    }
}

/// أقصى عدد لأسئلة المتابعة، وحدود طول كل منها.
const MAX_SUGGESTIONS: usize = 3;

/// يفصل أسطر «>> » في آخر الردّ عن نصّه: أسئلة متابعة يعرضها العارض تحت الردّ. سطر خارج الحدود يُسقط، ولا
/// يُفسَّر شيء آخر. ما يبقى هو الردّ كما كتبه النموذج.
pub(crate) fn split_suggestions(text: &str) -> (String, Vec<String>) {
    let mut lines: Vec<&str> = text.trim_end().lines().collect();
    let mut found: Vec<String> = Vec::new();
    while let Some(last) = lines.last() {
        let line = last.trim();
        if line.is_empty() {
            lines.pop();
            continue;
        }
        let Some(rest) = line.strip_prefix(">>") else { break };
        lines.pop();
        let item = rest.trim().trim_matches(|c: char| c == '"' || c == '«' || c == '»' || c == '*' || c == '-').trim();
        let n = item.chars().count();
        if (3..=140).contains(&n) && !item.chars().any(char::is_control) {
            found.push(item.to_string());
        }
    }
    found.reverse();
    found.truncate(MAX_SUGGESTIONS);
    (lines.join("\n").trim_end().to_string(), found)
}

/// عنوان مقترح صالح للعرض: سطر واحد بلا علامات تنصيص محيطة، بين حرفين و80 حرفًا. غير ذلك يُترك.
pub(crate) fn clean_title(raw: &str) -> Option<String> {
    let line = raw.lines().map(str::trim).find(|l| !l.is_empty())?;
    let line = line.trim_matches(|c: char| c == '"' || c == '\'' || c == '«' || c == '»' || c == '`' || c == '*' || c == '#').trim();
    let line = strip_planning_prefix(line);
    let count = line.chars().count();
    if !(2..=80).contains(&count) || line.chars().any(char::is_control) {
        return None;
    }
    Some(line)
}

/// المخطّط يسمّي المحادثة وهو في خطوة التخطيط، فيبدأ العنوان بـ«تخطيط» أو «خطة» أو "Planning"/"Plan:" (قِيس
/// 2026-10-05). تُحذف الكلمة الأولى وحدها إن تبعها نصّ؛ وفي الإنجليزية يُكبَّر أول حرف بعدها.
fn strip_planning_prefix(line: &str) -> String {
    for prefix in ["تخطيط ", "خطة: ", "خطة ", "Planning for ", "Planning ", "Plan for ", "Plan: "] {
        if let Some(rest) = line.strip_prefix(prefix) {
            let rest = rest.trim_start_matches([':', '-', '–', ' ']).trim();
            if rest.chars().count() >= 2 {
                let mut chars = rest.chars();
                return match chars.next() {
                    Some(first) if first.is_ascii_lowercase() => first.to_ascii_uppercase().to_string() + chars.as_str(),
                    _ => rest.to_string(),
                };
            }
        }
    }
    line.to_string()
}

/// ردّ لفّه النموذج في كائن JSON رغم طلب النصّ: يُؤخذ حقل الرسالة منه (message/reply/answer/text/content)،
/// وإلا فالنصّ كما هو. لا يُفسَّر شيء آخر فيه.
pub(crate) fn unwrap_reply(text: &str) -> String {
    let trimmed = text.trim();
    let body = trimmed.strip_prefix("```json").or_else(|| trimmed.strip_prefix("```")).map(|b| b.trim_end_matches("```").trim()).unwrap_or(trimmed);
    if body.starts_with('{') {
        if let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(body) {
            for key in ["message", "reply", "answer", "text", "content", "response"] {
                if let Some(serde_json::Value::String(value)) = map.get(key) {
                    if !value.trim().is_empty() {
                        return value.trim().to_string();
                    }
                }
            }
        }
    }
    trimmed.to_string()
}

/// يحذف كتلة استدلال مرئية (<think>…</think>) إن سبقت الردّ، ويشذّب الأطراف.
pub(crate) fn strip_reasoning(text: &str) -> String {
    let mut out = text.to_string();
    while let (Some(start), Some(end)) = (out.find("<think>"), out.find("</think>")) {
        if end < start {
            break;
        }
        out.replace_range(start..end + "</think>".len(), "");
    }
    out.trim().to_string()
}

/// وسم مُوجِّه لا يتّسع في نافذة النموذج.
pub const CONTEXT_TOO_LARGE: &str = "CONTEXT_TOO_LARGE";

/// وسم إخفاق عابر بتحديد معدّل، تتبعه مهلة المزوّد بالمللي ثانية إن قالها (`RATE_LIMITED:12000`).
pub const RATE_LIMITED: &str = "RATE_LIMITED";
/// رصيد المزوّد لا يكفي حتى أصغر سقف نافع: `PROVIDER_CREDIT_EXHAUSTED:<المطلوب>:<المتاح>`.
pub const CREDIT_EXHAUSTED: &str = "PROVIDER_CREDIT_EXHAUSTED";
/// خُفّض سقف المخرجات إلى ما يكفيه الرصيد، ويُعاد النداء مرة.
pub const CREDIT_LIMITED: &str = "CREDIT_LIMITED";

/// يقرأ من ردّ 402 «requested up to N tokens» و«can only afford M». صيغة OpenRouter؛ غيابهما = None.
pub fn credit_numbers(diagnostic: &str) -> (Option<u32>, Option<u32>) {
    let after = |marker: &str| -> Option<u32> {
        let at = diagnostic.find(marker)? + marker.len();
        let digits: String = diagnostic[at..].trim_start().chars().take_while(char::is_ascii_digit).collect();
        digits.parse().ok()
    };
    (after("requested up to"), after("can only afford"))
}

/// أدنى سقف مخرجات يُنصَّف إليه بعد رفض 413.
const MIN_OUTPUT_CAP: u32 = 1_024;

/// وسم ردّ استنفد سقف مخرجاته بلا محتوى ظاهر.
pub const OUTPUT_BUDGET_EXHAUSTED: &str = "OUTPUT_BUDGET_EXHAUSTED";

/// رموز إخفاق المزوّد العابرة: تُعاد بعد انتظار، لا تُصلَح كمخرجات.
fn is_transient(code: crate::p02::invocation::result::OutcomeCode) -> bool {
    use crate::p02::invocation::result::OutcomeCode as C;
    matches!(code, C::ProviderTimeout | C::ProviderUnreachable | C::ProviderInternalError | C::RateLimited | C::ModelUnavailable)
}

/// ردّ قطعه سقف الإخراج: بلا محتوى ظاهر، أو (حين يُنتظر عقد JSON) بأي محتوى — كائن قُطع قبل أن يُغلق
/// ليس عيب صياغة بل سقف استُهلك. قِيس 2026-10-02 بالنموذج الحقيقي: ردّ وصل 4068 رمزًا من 4096 فصُنّف «لا JSON»،
/// فأُعيد بالاستدلال نفسه، فاستُهلك السقف ثانيةً وفشلت المهمّة. الصنف الصحيح يجعل الإصلاح الواحد بلا استدلال.
fn cut_at_limit(finished_by_length: bool, text: &str, expects_json: bool) -> Option<&'static str> {
    if !finished_by_length {
        return None;
    }
    if text.trim().is_empty() {
        return Some("the reply reached its output limit with no visible content");
    }
    expects_json.then_some("the reply reached its output limit before its JSON was complete")
}

fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        format!("{}…(truncated)", text.chars().take(max).collect::<String>())
    }
}

/// المراقب الأعمى بنموذج يختاره المستخدم (خطة 2026-10-07، ADR-041 §3.2): نداء واحد عبر مسار Phase-02 نفسه (التوجيه وبوابة
/// الخروج)، بموجّه ثابت، يرى طلب المستخدم والاستدعاء المقترح وحدهما. ما ليس ALLOW صريحًا منعٌ، وتعذّر النداء منعٌ: فعلٌ عابر
/// للحدود لا يمرّ بصمت المراقب.
///
/// R-05 (2026-10-12): النداء يُسجَّل في مقبض تشغيل المهمّة (فيبلغه الإلغاء، وينسبه حارس الكلفة إلى المهمّة)، وتُحفظ حقائقه
/// لامتداده وميزانيته، ويُقال سبب غياب الحكم بدقّة. المهلة 60 ثانية، والإلغاء يقطعها.
pub struct InvocationMonitor {
    invocations: Arc<InvocationService>,
    session: String,
    model_id: String,
    clock: RuntimeClock,
    run: Option<MissionRunHandle>,
    facts: std::sync::Mutex<Vec<crate::p03::port::CallFacts>>,
}

impl InvocationMonitor {
    pub fn new(invocations: Arc<InvocationService>, session: &str, model_id: String, clock: RuntimeClock) -> Self {
        Self { invocations, session: session.to_string(), model_id, clock, run: None, facts: std::sync::Mutex::new(Vec::new()) }
    }

    /// يربط مقبض تشغيل المهمّة: الإلغاء والنسبة والتتبّع كنداءات الوكيل.
    pub fn with_run(mut self, run: MissionRunHandle) -> Self {
        self.run = Some(run);
        self
    }
}

impl crate::p03::watch::monitor::ActionMonitor for InvocationMonitor {
    fn review(&self, input: &crate::p03::watch::monitor::MonitorInput) -> crate::p03::watch::monitor::MonitorVerdict {
        use crate::p03::watch::monitor::{monitor_prompt, parse_verdict, MonitorVerdict, MONITOR_INSTRUCTION};
        if self.run.as_ref().is_some_and(MissionRunHandle::is_cancelled) {
            return MonitorVerdict::Unavailable("CANCELLED".into());
        }
        let invocation_id = self.clock.id();
        let request = InvokeInput {
            native_tools: Vec::new(),
            invocation_id: invocation_id.clone(),
            routing_mode: crate::p02::routing::RoutingMode::Manual,
            model_id: Some(self.model_id.clone()),
            required_capabilities: Vec::new(),
            project_id: None,
            context_source_ids: Vec::new(),
            messages: vec![ChatMessage::text(Role::User, monitor_prompt(input))],
            system_instruction: Some(MONITOR_INSTRUCTION.to_string()),
            temperature: Some(0.0),
            max_output_tokens: Some(600),
            response_format: ResponseFormat::Text,
            timeout_ms: Some(60_000),
            idle_timeout_ms: None,
            fit_output_to_window: true,
            scale_output_to_model: false,
            reasoning_effort: Some(ReasoningEffort::Low),
            prefer_structured_output: false,
        };
        if let Some(run) = &self.run {
            run.note_invocation(&invocation_id);
        }
        let outcome = self.invocations.invoke(request, &self.session);
        if let Some(run) = &self.run {
            run.forget_invocation(&invocation_id);
        }
        let result = match outcome {
            Ok(result) => result,
            Err(e) => return MonitorVerdict::Unavailable(format!("NO_MODEL: {}", format!("{e:?}").chars().take(80).collect::<String>())),
        };
        if let Ok(mut facts) = self.facts.lock() {
            facts.push(crate::p03::port::CallFacts {
                invocation_id: invocation_id.clone(),
                model_id: result.routing.model_id.clone(),
                provider_id: result.routing.provider_id.clone(),
                input_tokens: result.usage.as_ref().and_then(|u| u.input_tokens.value),
                output_tokens: result.usage.as_ref().and_then(|u| u.output_tokens.value),
                latency_ms: Some(result.timing.total.value),
                status: match result.status {
                    InvokeStatus::Completed => "OK",
                    InvokeStatus::Cancelled => "CANCELLED",
                    InvokeStatus::Denied => "DENIED",
                    InvokeStatus::Failed | InvokeStatus::TimedOut => "ERROR",
                },
                reason: result.error.as_ref().map(|e| format!("{:?}", e.code).chars().take(60).collect()),
            });
        }
        match result.status {
            InvokeStatus::Completed => match result.output {
                Some(output) => parse_verdict(&strip_reasoning(&output.text)),
                None => MonitorVerdict::Unclear("the monitor returned no text".into()),
            },
            InvokeStatus::Cancelled => MonitorVerdict::Unavailable("CANCELLED".into()),
            // التوجيه أو بوابة الخروج رفضا نموذج المراقب (غير مختار، أو غير متاح، أو تمنعه سياسة): لا حكم.
            InvokeStatus::Denied => MonitorVerdict::Unavailable(format!(
                "MODEL_DENIED: {}",
                result.routing.reason_codes.iter().filter_map(|r| serde_json::to_value(r).ok().and_then(|v| v.as_str().map(str::to_string))).collect::<Vec<_>>().join(",")
            )),
            InvokeStatus::TimedOut => MonitorVerdict::Unavailable("PROVIDER_TIMEOUT".into()),
            InvokeStatus::Failed => MonitorVerdict::Unavailable(format!("PROVIDER_UNAVAILABLE: {}", result.error.map(|e| format!("{:?}", e.code)).unwrap_or_default())),
        }
    }

    fn take_call_facts(&self) -> Vec<crate::p03::port::CallFacts> {
        self.facts.lock().map(|mut f| std::mem::take(&mut *f)).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {

    /// 2026-11-13: ردّ OpenRouter 402 كما وصل في التطبيق (مع التنقيح). الأرقام تُقرأ، والغياب None.
    #[test]
    fn credit_numbers_are_read_from_an_openrouter_402() {
        let body = r#"http 402: {"error":{"message":"This request requires more credits, or fewer max_tokens. [REDACTED] requested up to 16384 tokens, [REDACTED] can only afford 241. To increase, visit"#;
        assert_eq!(credit_numbers(body), (Some(16384), Some(241)));
        assert_eq!(credit_numbers("http 402: payment required"), (None, None));
    }

    #[test]
    fn a_reply_cut_by_the_output_limit_is_classed_as_an_exhausted_budget_when_json_was_expected() {
        assert_eq!(super::cut_at_limit(false, "", true), None);
        assert!(super::cut_at_limit(true, "  ", false).is_some(), "an empty reply at the limit is always exhausted");
        assert!(super::cut_at_limit(true, "{\"narration\":\"I will", true).unwrap().contains("before its JSON was complete"));
        // ردّ نصّي حرّ (الردّ على المستخدم) قطعه السقف يبقى نصًّا يُعرض، لا خطأ.
        assert_eq!(super::cut_at_limit(true, "Hello and welcome", false), None);
    }

    #[test]
    fn follow_up_suggestions_are_split_from_the_end_of_a_reply_and_bounded() {
        let (text, found) = split_suggestions("Tokyo is the capital.\n\n>> What is its population?\n>> \"Show me a map\"\n>> x\n");
        assert_eq!(text, "Tokyo is the capital.");
        // سطر أقصر من الحدّ يُسقط، والعلامات المحيطة تُزال.
        assert_eq!(found, vec!["What is its population?".to_string(), "Show me a map".to_string()]);
        // «>>» في وسط النصّ ليست اقتراحًا، والحدّ ثلاثة: الثلاثة الأولى بترتيب كتابتها.
        let (text, found) = split_suggestions("a >> b\nbody\n>> one one\n>> two two\n>> three three\n>> four four");
        assert_eq!(text, "a >> b\nbody");
        assert_eq!(found, vec!["one one".to_string(), "two two".to_string(), "three three".to_string()]);
        // ردّ بلا اقتراحات يبقى كما هو.
        assert_eq!(split_suggestions("hello").0, "hello");
    }

    use super::*;

    #[test]
    fn the_default_binding_asks_for_no_capability_the_provider_did_not_declare() {
        let binding = MissionModelBinding::default_model();
        assert_eq!(binding.structured_output, StructuredOutputMode::ContractInPromptOnly);
        assert!(binding.required_capabilities.is_empty());
    }

    #[test]
    fn asking_for_provider_json_mode_also_requires_the_declared_capability() {
        // وإلا اختار التوجيهُ نموذجًا لا يُعلنها ثم رُفض النداء بعد اختياره.
        let binding = MissionModelBinding::default_model().with_provider_json_mode();
        assert_eq!(binding.structured_output, StructuredOutputMode::ProviderJsonMode);
        assert!(binding.required_capabilities.contains(&ModelCapability::Json));
        // وطلبها مرّتين لا يكرّرها.
        let twice = binding.clone().with_provider_json_mode();
        assert_eq!(twice.required_capabilities.iter().filter(|c| **c == ModelCapability::Json).count(), 1);
    }

    #[test]
    fn a_proposed_title_is_kept_only_when_it_is_one_short_clean_line() {
        assert_eq!(clean_title("  «تحية قصيرة»  ").as_deref(), Some("تحية قصيرة"));
        assert_eq!(clean_title("
\"Water benefits report\"
extra").as_deref(), Some("Water benefits report"));
        assert_eq!(clean_title(""), None);
        assert_eq!(clean_title("x"), None);
        assert_eq!(clean_title(&"ط".repeat(81)), None);
    }

    // قِيس 2026-10-05 على نموذجين محليين: «تخطيط تحية بسيطة» و«تخطيط مستند فوائد شرب الماء». العنوان يسمّي طلب
    // المستخدم، لا خطوة التخطيط التي كتبه فيها المخطّط.
    #[test]
    fn a_title_names_the_request_not_the_planning_step() {
        assert_eq!(clean_title("تخطيط تحية بسيطة").as_deref(), Some("تحية بسيطة"));
        assert_eq!(clean_title("تخطيط مستند فوائد شرب الماء").as_deref(), Some("مستند فوائد شرب الماء"));
        assert_eq!(clean_title("خطة: تقرير المبيعات").as_deref(), Some("تقرير المبيعات"));
        assert_eq!(clean_title("Planning a short greeting").as_deref(), Some("A short greeting"));
        assert_eq!(clean_title("Plan: Water benefits report").as_deref(), Some("Water benefits report"));
        // كلمة «تخطيط» وحدها، أو في وسط العنوان، تبقى كما هي.
        assert_eq!(clean_title("تخطيط").as_deref(), Some("تخطيط"));
        assert_eq!(clean_title("دليل تخطيط المدن").as_deref(), Some("دليل تخطيط المدن"));
    }

    #[test]
    fn a_reply_wrapped_in_json_is_unwrapped_and_plain_text_is_kept() {
        // قِيس 2026-10-01 على نموذج محلي: {"action":"finish","message":"هلا! …"}
        assert_eq!(unwrap_reply("{\"action\":\"finish\",\"message\":\"هلا! كيف أقدر أساعدك؟\"}"), "هلا! كيف أقدر أساعدك؟");
        assert_eq!(unwrap_reply("```json\n{\"reply\":\"أهلًا\"}\n```"), "أهلًا");
        assert_eq!(unwrap_reply("أهلًا بك {وهذا ليس JSON}"), "أهلًا بك {وهذا ليس JSON}");
        assert_eq!(unwrap_reply("{\"other\":1}"), "{\"other\":1}");
    }

    #[test]
    fn a_bare_json_object_is_extracted() {
        assert_eq!(extract_json(r#"{"a":1}"#).unwrap(), r#"{"a":1}"#);
    }

    #[test]
    fn a_fenced_json_object_is_extracted() {
        let text = "here you go:\n```json\n{\"tasks\":[]}\n```\nhope that helps";
        assert_eq!(extract_json(text).unwrap(), "{\"tasks\":[]}");
    }

    #[test]
    fn text_without_any_object_is_refused() {
        assert!(matches!(extract_json("no json here"), Err(ModelError::InvalidOutput(_))));
    }

    #[test]
    fn an_unknown_field_is_refused_rather_than_ignored() {
        let out: Result<ReviewResultDto, _> = parse(r#"{"verdict":"ACCEPT","notes":"ok","approved_by":"me"}"#);
        assert!(matches!(out, Err(ModelError::InvalidOutput(_))), "an undeclared field was accepted");
    }

    #[test]
    fn a_free_form_approval_is_not_a_review() {
        let out: Result<ReviewResultDto, _> = parse("looks good to me!");
        assert!(matches!(out, Err(ModelError::InvalidOutput(_))));
    }

    #[test]
    fn an_unknown_verdict_is_refused() {
        let out: Result<ReviewResultDto, _> = parse(r#"{"verdict":"DEFINITELY_SHIP_IT","notes":"n"}"#);
        assert!(matches!(out, Err(ModelError::InvalidOutput(_))));
    }

    #[test]
    fn no_tool_contract_is_offered_when_no_tool_exists() {
        // عرض أداة غير موجودة يدعو النموذج إلى اختراع اسم يُرفض بعدها بلا سبب مفهوم.
        assert!(tool_contract_for(None, &[]).is_none());
        assert!(tool_contract_for(Some("polaris.skill.external-tooling"), &[]).is_none());
        assert!(tool_contract_for(None, &["polaris.tool.context.read".to_string()]).is_none());
    }

    #[test]
    fn the_tool_contract_lists_only_registered_identifiers() {
        let contract = tool_contract_for(Some("polaris.skill.local-analysis"), &["polaris.tool.context.read".to_string()])
            .expect("a contract is offered");
        assert!(contract.contains("polaris.tool.context.read"));
        assert!(contract.contains("cannot create a tool"));
        assert!(contract.contains("waits for a human decision"));
    }

}