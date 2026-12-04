// طلب حفظ صريح من المستخدم: «تذكّر …»، «احفظ في ذاكرتك …»، «remember that …».
//
// العيب الذي يغلقه (DEF-13، قِيس مجددًا 2026-11-15 على codex-cli:gpt-5.6-luna): قال الوكيل «سأتذكّر» ولم يحفظ شيئًا بنطاق
// المستخدم، فلم يعرف المعلومة في المهمّة التالية. الحفظ هنا لا يعتمد على أن يستدعي النموذج أداة: نصّ المستخدم نفسه هو
// المحفوظ، بنطاقه، وقوله الصريح هو الموافقة. الكشف حتمي بمفردات مغلقة، ولا يحفظ سؤالًا («هل تتذكّر…؟») ولا نصّ نموذج.

/// أقصى طول للمحفوظ: ما زاد طلبُ عمل لا معلومة تُحفظ.
const MAX_FACT_CHARS: usize = 600;

/// بادئات الطلب الصريح، بالعربية (بتشكيل وبدونه) والإنجليزية. تُطابق في أول النصّ فقط.
const TRIGGERS_AR: [&str; 12] = [
    "تذكّر دائمًا", "تذكر دائما", "تذكّر دائما", "تذكر دائمًا", "احفظ في ذاكرتك", "احفظ هذه المعلومة", "احفظ المعلومة", "لا تنسَ", "لا تنس", "تذكّر", "تذكر", "اعرف أن",
];
const TRIGGERS_EN: [&str; 5] = ["please remember", "remember that", "remember:", "remember", "keep in mind that"];

/// المعلومة المطلوب حفظها إن كان النصّ طلب حفظ صريحًا، بلا بادئته.
pub fn explicit_fact(request: &str) -> Option<String> {
    let text = request.trim();
    if text.is_empty() || text.ends_with('?') || text.ends_with('؟') {
        return None;
    }
    let lower = text.to_lowercase();
    let rest = TRIGGERS_AR
        .iter()
        .find(|t| text.starts_with(*t))
        .map(|t| &text[t.len()..])
        .or_else(|| TRIGGERS_EN.iter().find(|t| lower.starts_with(*t)).map(|t| &text[t.len()..]))?;
    // «تذكّرت» أو «remembering» ليست أمرًا: البادئة تليها فاصلة أو مسافة أو نقطتان.
    let next = rest.chars().next()?;
    if !(next.is_whitespace() || matches!(next, ':' | '،' | ',' | '-' | '—')) {
        return None;
    }
    let fact = rest.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '،' | ',' | '-' | '—'));
    let fact = fact.strip_prefix("أن ").or_else(|| fact.strip_prefix("that ")).unwrap_or(fact).trim();
    (fact.chars().count() >= 3 && fact.chars().count() <= MAX_FACT_CHARS).then(|| fact.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_explicit_request_to_remember_yields_the_users_own_words() {
        assert_eq!(explicit_fact("تذكّر دائمًا: اسم مقهاي «نجمة الشمال» وموقعه في حي النرجس بالرياض.").as_deref(), Some("اسم مقهاي «نجمة الشمال» وموقعه في حي النرجس بالرياض."));
        assert_eq!(explicit_fact("تذكر أن عملتي الريال").as_deref(), Some("عملتي الريال"));
        assert_eq!(explicit_fact("احفظ في ذاكرتك أني أفضّل التقارير المختصرة").as_deref(), Some("أني أفضّل التقارير المختصرة"));
        assert_eq!(explicit_fact("Remember that my company is called Sahm.").as_deref(), Some("my company is called Sahm."));
        assert_eq!(explicit_fact("please remember: deadlines are on Thursdays").as_deref(), Some("deadlines are on Thursdays"));
    }

    #[test]
    fn questions_ordinary_requests_and_other_words_are_not_requests_to_remember() {
        for text in [
            "ما اسم مقهاي وأين موقعه؟",
            "هل تتذكّر اسم مقهاي؟",
            "تذكّرت أني نسيت الملف",
            "أنشئ ملف Excel لميزانية المقهى",
            "remembering the past is hard",
            "Do you remember my name?",
            "تذكّر",
            "",
        ] {
            assert_eq!(explicit_fact(text), None, "{text}");
        }
    }
}
