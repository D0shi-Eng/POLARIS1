// عرض Markdown من مخرجات النموذج: بيانات لا HTML، ومعادلاته تُقرأ بترتيبها داخل النصّ العربي.

import "./support/dom";

import assert from "node:assert/strict";
import { test } from "node:test";
import { act } from "react";
import { createRoot } from "react-dom/client";

import { Markdown } from "../src/ui/components/Markdown";

function render(source: string): HTMLElement {
  const host = document.createElement("div");
  host.setAttribute("dir", "rtl");
  document.body.appendChild(host);
  act(() => {
    createRoot(host).render(<Markdown source={source} />);
  });
  return host;
}

test("an arithmetic equation inside Arabic text is isolated left-to-right, bold parts included", () => {
  // قيس 2026-10-01: «500,000 − 350,000 = 150,000» عُرضت مقلوبة داخل سطر عربي.
  const host = render("- صافي الربح = 500,000 − 350,000 = **150,000** ريال\n- الربح = 150,000 − 80,000 = **70,000 ريال**\n\nالهامش 30% من الإيرادات.");
  const math = [...host.querySelectorAll("bdi.md__math")];
  assert.equal(math.length, 2, "only the equations are isolated");
  assert.equal(math[0]?.getAttribute("dir"), "ltr");
  assert.equal(math[0]?.textContent, "500,000 − 350,000 = 150,000");
  assert.ok(math[0]?.querySelector("strong")?.textContent === "150,000", "the bold result lost its emphasis");
  // عريض يضمّ الرقم ووحدته حدٌّ واحد: لا تبقى علامات ** ظاهرة.
  assert.equal(math[1]?.textContent, "150,000 − 80,000 = 70,000 ريال");
  assert.ok(!host.textContent?.includes("**"), "raw emphasis markers leaked");
  // رقم منفرد ليس معادلة: يبقى في مجرى النصّ.
  assert.ok(host.textContent?.includes("الهامش 30% من الإيرادات."));
  // لا HTML من المصدر.
  const hostile = render("1 + 1 = <img src=x onerror=alert(1)>");
  assert.equal(hostile.querySelectorAll("img").length, 0);
});

test("each block and list item takes its direction from most of its words, not its first strong letter", () => {
  // قيس على الشاشة 2026-12-04 (ملاحظة المالك): بند «7 × 6 = 42» بلا حروف صار LTR فقفز بعيدًا عن نقطته،
  // و«من 1 إلى 50 = 42925» عُزلت معادلةً فقُرئت «إلى 42925 = 50».
  const host = render("تم الحساب بـ Python:\n\n- 7 × 6 = **42**\n- مجموع مربعات الأعداد من 1 إلى 50 = **42925**\n\nوحُفظ الناتج في: `outputs/squares.txt`");
  const items = [...host.querySelectorAll(".md__list > li")];
  assert.deepEqual(items.map((li) => li.getAttribute("dir")), ["rtl", "rtl"], "a list item without letters inherits its list's direction");
  assert.equal(items[0]?.querySelector("bdi.md__math")?.textContent, "7 × 6 = 42", "a standalone equation stays isolated left-to-right");
  assert.equal(items[1]?.querySelector("bdi.md__math"), null, "a number that ends an Arabic phrase is not cut out of it");
  assert.equal(items[1]?.textContent, "مجموع مربعات الأعداد من 1 إلى 50 = 42925");
  const paragraphs = [...host.querySelectorAll(".md__p")];
  assert.deepEqual(paragraphs.map((p) => p.getAttribute("dir")), ["rtl", "rtl"], "an English word, a code path or a file name does not turn an Arabic line left-to-right");
  const english = render("Run the build with `npm run build` and open the report.\n\n- the total is 42\n- 7 × 6 = 42");
  assert.equal(english.querySelector(".md__p")?.getAttribute("dir"), "ltr");
  assert.deepEqual([...english.querySelectorAll(".md__list > li")].map((li) => li.getAttribute("dir")), ["ltr", "ltr"]);
  const mixed = render("Python احسب مجموع الأعداد بسرعة");
  assert.equal(mixed.querySelector(".md__p")?.getAttribute("dir"), "rtl", "an Arabic sentence that starts with an English word stays right-to-left");
});
