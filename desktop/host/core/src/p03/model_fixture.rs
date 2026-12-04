// مصدر أدلّة مقيسة حتمي — TEST FIXTURE (البند 92/136). نموذج الرسم الحتمي حُذف مع مسار الرسم
// (المرحلة 3، 2026-11-17): الاختبارات تقود حلقة الوكيل بنماذج حلقة مبرمَجة.

use super::evidence::EvidenceType;
use super::port::{
    EvidenceStance, TrustedEvidence, TrustedEvidenceSource,
};
use super::task::TaskType;

/// مصدر أدلّة مقيسة حتمي — TEST FIXTURE.
///
/// يقف مكان مُشغّل اختبارات حقيقي أو مسبار قياس: شيء خارج النموذج ينتج قياسًا.
/// وجوده هو ما يجعل ادّعاءً قابلًا للتحقق؛ وبغيابه يبقى ادّعاء الوكيل غير محقَّق
/// مهما سمّى دليله. هذا هو الفرق الذي تحرسه طبقة الحقيقة.
pub struct FixtureTrustedEvidence {
    evidence_type: EvidenceType,
    producer: String,
}

impl FixtureTrustedEvidence {
    /// قياس وقت تشغيل، كما ينتجه مسبار موثوق.
    pub fn runtime_measurement() -> Self {
        Self { evidence_type: EvidenceType::RuntimeMeasurement, producer: "polaris.runtime.probe".into() }
    }

    /// نتيجة اختبار حقيقية، كما ينتجها مُشغّل الاختبارات.
    pub fn test_result() -> Self {
        Self { evidence_type: EvidenceType::TestResult, producer: "polaris.test.runner".into() }
    }
}

impl TrustedEvidenceSource for FixtureTrustedEvidence {
    fn evidence_for(&self, _mission_id: &str, task_id: &str, task_type: TaskType) -> Vec<TrustedEvidence> {
        vec![TrustedEvidence {
            evidence_type: self.evidence_type,
            producer: self.producer.clone(),
            source_ref: format!("probe:{}:{}", task_type.as_str(), task_id),
            // القياس يُظهر القيمة التي يدّعيها الادّعاء المهيكل (status: PASS)، كما يجب لكي يحقّقه (ADR-041 §3.3).
            summary: format!("a measured result for {}: status PASS", task_type.as_str()),
            lineage: vec![format!("probe:{}:{}", task_type.as_str(), task_id)],
            digest: crate::digest::sha256_hex(format!("{}:{}", task_type.as_str(), task_id).as_bytes()),
            stance: EvidenceStance::Supports,
        }]
    }
}
