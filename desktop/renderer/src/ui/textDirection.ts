// اتجاه النصّ من لغته (2026-12-04، ملاحظة المالك على الشاشة): `dir="auto"` و`unicode-bidi: plaintext`
// يأخذان الاتجاه من أوّل حرف قويّ، فجملة عربية تبدأ بكلمة إنجليزية («Python احسب…») تُعرض LTR كلّها،
// وسطر بلا حروف («7 × 6 = 42») يصير LTR فيقفز بعيدًا عن نقطة بنده. هنا يُحسب الاتجاه من أغلبية
// الكلمات (العربية وما في نطاقها RTL، واللاتينية وما يشبهها LTR)، بعد استبعاد الشيفرة والروابط والمسارات
// التي لا تحدّد لغة الجملة. نصّ بلا كلمات يرث اتجاه ما حوله.

export type TextDirection = "rtl" | "ltr";

const RTL_LETTER = /[֐-ࣿיִ-﷿ﹰ-﻿]/u;
// بلا × (U+00D7) و÷ (U+00F7): علامتا حساب لا حرفان.
const LTR_LETTER = /[A-Za-zÀ-ÖØ-öø-ɏͰ-ϿЀ-ӿ]/u;
// ما لا يحدّد لغة الجملة: شيفرة داخل السطر، وعنوان رابط، ومسار أو اسم ملف أو عنوان.
const NOT_LANGUAGE = /`[^`]*`|\]\([^)]*\)|\b[a-z][a-z0-9+.-]*:\/\/\S+|\S*[\\/]\S*|\S+\.[A-Za-z0-9]{1,5}\b/gu;

/** اتجاه النصّ من أغلبية كلماته؛ عند التعادل أوّل كلمة ذات اتجاه؛ بلا كلمات يُعاد `fallback`. */
export function textDirection(text: string, fallback?: TextDirection): TextDirection | undefined {
  let rtl = 0;
  let ltr = 0;
  let first: TextDirection | undefined;
  for (const word of text.replace(NOT_LANGUAGE, " ").split(/\s+/u)) {
    const isRtl = RTL_LETTER.test(word);
    const isLtr = !isRtl && LTR_LETTER.test(word);
    if (isRtl) rtl += 1;
    if (isLtr) ltr += 1;
    if (first === undefined && (isRtl || isLtr)) first = isRtl ? "rtl" : "ltr";
  }
  if (rtl === ltr) return first ?? fallback;
  return rtl > ltr ? "rtl" : "ltr";
}

/** هل ينتهي النصّ (بعد المسافات) بحرف من خطّ يُكتب من اليمين؟ */
export function endsWithRtlLetter(text: string): boolean {
  const trimmed = text.trimEnd();
  return trimmed !== "" && RTL_LETTER.test(trimmed[trimmed.length - 1] ?? "");
}
