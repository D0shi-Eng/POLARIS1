// عرض المصنّف وCSV جدولًا: النصّ المستخرج يُقرأ أوراقًا وصفوفًا، والأعداد بفواصل الآلاف.

import assert from "node:assert/strict";
import { test } from "node:test";

import { displayCell, isNumeric, parseSheets, resolveFormulas } from "../src/ui/sheetTable";

test("simple formulas show their value and unknown ones stay as written", () => {
  const rows = [
    ["الشهر", "الرياض", "جدة", "الفرق"],
    ["يناير", "118000", "105000", "=C2-B2"],
    ["فبراير", "121500", "108500", "=C3-B3"],
    ["الإجمالي", "=SUM(B2:B3)", "=SUM(C2:C3)", "=SUM(D2:D3)"],
    ["أخرى", "=VLOOKUP(A2,A1:B3,2)", "", ""],
  ];
  const out = resolveFormulas(rows);
  assert.deepEqual(out[1]?.[3], "-13000");
  assert.deepEqual(out[3], ["الإجمالي", "239500", "213500", "-26000"]);
  assert.equal(out[4]?.[1], "=VLOOKUP(A2,A1:B3,2)");
});

test("an extracted workbook becomes sheets of aligned cells", () => {
  const text = "# sheet: المبيعات\nالشهر\tالرياض\tجدة\r\nيناير\t120000\t105000\n\n# sheet: ملخص\nالمجموع\t1691000\n";
  const sheets = parseSheets(text, false);
  assert.equal(sheets.length, 2);
  assert.equal(sheets[0]?.name, "المبيعات");
  assert.deepEqual(sheets[0]?.rows, [["الشهر", "الرياض", "جدة"], ["يناير", "120000", "105000"]]);
  assert.deepEqual(sheets[1]?.rows, [["المجموع", "1691000"]]);
});

test("a csv keeps quoted commas inside one cell", () => {
  const sheets = parseSheets('name,note\n"Sahm, Ltd","said ""hi"""\n', true);
  assert.deepEqual(sheets[0]?.rows[1], ["Sahm, Ltd", 'said "hi"']);
});

test("numbers get thousands separators and formulas or words stay as written", () => {
  assert.equal(displayCell("1691000"), "1,691,000");
  assert.equal(displayCell("4500.75"), "4,500.75");
  assert.equal(displayCell("=SUM(B2:B9)"), "=SUM(B2:B9)");
  assert.equal(displayCell("يناير"), "يناير");
  assert.equal(isNumeric(" 120000 "), true);
  assert.equal(isNumeric("A1"), false);
});
