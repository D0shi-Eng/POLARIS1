// محرّك إدارة السياق (2026-12-16): قياس حجم محادثة الجلسة لحظيًّا مقابل نافذة النموذج، وكشف أسباب تضخّمها، والضغط اليدوي
// (`/compact`) بملخّص مهيكل حتميّ، ونقاط الاستعادة والاستعادة نفسها. كل ذلك على سجلّ الجلسة append-only (ADR-041 §3.2).
//
// ما كان قائمًا ويبقى كما هو: الحلقة تقلّم نواتج الأدوات القديمة وتلخّص بنموذجها حين تبلغ المحادثة حدّها (`runtime::agentic::compact`).
// هذا المحرّك يضيف ما لم يكن: رؤية الحجم وأسبابه قبل الحدّ، وضغطًا بلا نداء نموذج لا يُسقط طلبًا ولا قيدًا ولا حالة مهمّة،
// واستعادة ما طُوي.

pub mod digest;
pub mod engine;
pub mod usage;

pub use engine::{Checkpoint, CompactOutcome, CompactTrigger, ContextEngine, ContextError, ContextReport, RestoreOutcome, MAX_KEEP_TURNS};
pub use usage::{ContextLevel, ContextUsage};
