// المهامّ الطويلة (2026-11-17، docs/remediation/LONG-HORIZON-2026-11-17): قاعدتان نقيّتان تقرأهما حلقة الوكيل.
//
// 1) حارس الخطة (RC-2): ردّ نهائي والخطة فيها خطوات مفتوحة يعيد الوكيل إلى العمل، ثلاث مرّات على الأكثر لكل حالة خطة لم
//    تتغيّر؛ وتغيُّر الخطوات المفتوحة يبدأ عدًّا جديدًا. الفكرة من jcode (MIT، `crates/jcode-todo-policy/src/followup.rs`،
//    `IncompleteTodoBudget`)، مكتوبة من جديد لنموذج POLARIS.
// 2) سقف الأدوار بالتقدّم (RC-1): الحدّ الثابت لا يعني «بلا تقدّم». حين يقترب الحدّ ويكون العمل قد تقدّم بقياس قريبًا (خطوة
//    خطة نجحت بأداة، أو ملف جديد في المساحة)، يُمدَّد بدفعة، حتى سقف صلب. وميزانية المهمّة (النداءات والزمن والرموز) فوق ذلك كله.

/// أقصى مرّات يُعاد فيها الوكيل إلى العمل لحالة خطة مفتوحة لم تتغيّر.
pub const MAX_OPEN_PLAN_NUDGES: u8 = 3;
/// الأدوار التي يضيفها التمديد الواحد.
pub const TURN_EXTENSION: u32 = 20;
/// التقدّم يُعدّ حديثًا إن وقع خلال هذا العدد من الأدوار الأخيرة.
pub const PROGRESS_WINDOW: u32 = 10;
/// السقف الصلب لأدوار الحلقة الرئيسة مهما تقدّم العمل.
pub const MAX_EXTENDED_TURNS: u32 = 240;

/// RC-4a (قِيس 2026-11-17، LONG-2): وزن رمز الإدخال المعاد من ذاكرة البادئة في ميزانية المهمّة، بالألف. المحادثة الطويلة
/// تعيد سياقها كل دور، فيكبر مجموع الإدخال تربيعيًّا وأغلبه مخزَّن (76% في LONG-2). المزوّدون يحاسبونه بنحو العُشر.
pub const CACHED_INPUT_PERMILLE: u64 = 100;

/// رموز الإدخال التي تُحسب على الميزانية: الجديد كاملًا، والمخزَّن بوزنه. المخزَّن لا يتجاوز الإدخال.
pub fn charged_input(input_tokens: u64, cached_input_tokens: u64) -> u64 {
    let cached = cached_input_tokens.min(input_tokens);
    (input_tokens - cached) + cached * CACHED_INPUT_PERMILLE / 1_000
}

/// عدّاد حارس الخطة لمهمّة واحدة.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlanGate {
    fingerprint: Option<Vec<String>>,
    attempts: u8,
}

impl PlanGate {
    /// هل يُعاد الوكيل إلى العمل لهذه الخطوات المفتوحة؟ قائمة فارغة: لا، ويُصفَّر العدّ.
    pub fn allow(&mut self, open: &[String]) -> bool {
        if open.is_empty() {
            *self = Self::default();
            return false;
        }
        if self.fingerprint.as_deref() != Some(open) {
            self.fingerprint = Some(open.to_vec());
            self.attempts = 0;
        }
        if self.attempts >= MAX_OPEN_PLAN_NUDGES {
            return false;
        }
        self.attempts += 1;
        true
    }
}

/// الملاحظة التي تعيد الوكيل إلى خطوات خطته المفتوحة.
pub fn open_plan_note(open: &[String]) -> String {
    let mut note = String::from("[POLARIS] Your plan still has steps that are not completed:\n");
    for step in open.iter().take(12) {
        note.push_str(&format!("- {step}\n"));
    }
    note.push_str(
        "Continue the work on them now with tool calls, and mark each step completed after a tool result confirms it. \
If a step is no longer needed, or truly cannot be done (it needs the user, a login, or something you cannot reach), \
send update_plan without it first, then say why in your final message.",
    );
    note
}

/// مقياس التقدّم: خطوات خطة نجحت بأداة، وعدد ملفات المساحة.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ProgressMark {
    pub succeeded_steps: usize,
    pub workspace_files: usize,
}

/// حالة سقف الأدوار في حلقة واحدة.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TurnAllowance {
    pub extra: u32,
    mark: ProgressMark,
    last_progress_turn: u32,
}

impl TurnAllowance {
    /// الحدّ الفعلي بعد التمديدات.
    pub fn limit(&self, base: u32) -> u32 {
        base.saturating_add(self.extra)
    }

    /// يسجّل المقياس عند بداية الدور، ويمدّد إن اقترب الحدّ والتقدّم حديث. يُرجع عدد الأدوار المضافة الآن (0 إن لم يُمدَّد).
    pub fn observe(&mut self, turn: u32, base: u32, mark: ProgressMark, near: u32) -> u32 {
        if mark != self.mark {
            self.mark = mark;
            self.last_progress_turn = turn;
        }
        let limit = self.limit(base);
        let close = turn.saturating_add(near) >= limit;
        let recent = turn.saturating_sub(self.last_progress_turn) < PROGRESS_WINDOW && mark != ProgressMark::default();
        if !close || !recent || limit >= MAX_EXTENDED_TURNS {
            return 0;
        }
        let add = TURN_EXTENSION.min(MAX_EXTENDED_TURNS - limit);
        self.extra += add;
        add
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn an_unchanged_open_plan_is_allowed_three_times_then_refused() {
        let mut gate = PlanGate::default();
        let steps = open(&["a", "b"]);
        assert!(gate.allow(&steps) && gate.allow(&steps) && gate.allow(&steps));
        assert!(!gate.allow(&steps));
    }

    #[test]
    fn a_changed_open_plan_starts_a_new_count_and_an_empty_one_resets() {
        let mut gate = PlanGate::default();
        for _ in 0..3 {
            gate.allow(&open(&["a", "b"]));
        }
        assert!(gate.allow(&open(&["b"])), "progress must earn a fresh budget");
        assert!(!gate.allow(&[]));
        assert_eq!(gate, PlanGate::default());
    }

    #[test]
    fn the_cap_extends_only_near_the_limit_with_recent_progress_and_never_past_the_hard_cap() {
        let mut a = TurnAllowance::default();
        let some = ProgressMark { succeeded_steps: 0, workspace_files: 1 };
        assert_eq!(a.observe(10, 60, some, 3), 0, "far from the limit");
        let more = ProgressMark { succeeded_steps: 0, workspace_files: 2 };
        assert_eq!(a.observe(57, 60, more, 3), TURN_EXTENSION);
        assert_eq!(a.limit(60), 80);
        // لا تقدّم منذ الدور 57: عند 77 مضت 20 دورًا، فلا تمديد.
        assert_eq!(a.observe(77, 60, more, 3), 0);
        let mut b = TurnAllowance { extra: MAX_EXTENDED_TURNS - 60 - 5, ..Default::default() };
        let mut added = 0;
        for turn in 0..MAX_EXTENDED_TURNS {
            added += b.observe(turn, 60, ProgressMark { succeeded_steps: 0, workspace_files: turn as usize + 1 }, 3);
        }
        assert_eq!(b.limit(60), MAX_EXTENDED_TURNS);
        assert_eq!(added, 5);
    }

    #[test]
    fn cached_input_is_charged_at_a_tenth_and_never_more_than_the_input() {
        assert_eq!(charged_input(1_000_000, 950_000), 50_000 + 95_000);
        assert_eq!(charged_input(1_000, 0), 1_000);
        assert_eq!(charged_input(1_000, 5_000), 100, "a cached count above the input is clamped to it");
    }

    #[test]
    fn no_measured_work_never_extends() {
        let mut a = TurnAllowance::default();
        assert_eq!(a.observe(58, 60, ProgressMark::default(), 3), 0);
    }
}
