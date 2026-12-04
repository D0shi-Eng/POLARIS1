// نصّ عادي (رسالة المستخدم) بأسطر يأخذ كلٌّ منها اتجاه لغته، والعنصر كلّه اتجاه أغلب كلماته.
// يحلّ محلّ `unicode-bidi: plaintext` الذي يأخذ الاتجاه من أوّل حرف قويّ في السطر (2026-12-04).

import { textDirection } from "../textDirection";

export function DirectedText({ text, className }: { readonly text: string; readonly className?: string }) {
  const whole = textDirection(text);
  return (
    <div className={className} dir={whole ?? "auto"}>
      {text.split("\n").map((line, n) => (
        <span key={n} className="dtext__line" dir={textDirection(line, whole) ?? "auto"}>
          {line === "" ? <br /> : line}
        </span>
      ))}
    </div>
  );
}
