// اتجاه رسائل المحادثة من لغتها (2026-12-04، ملاحظة المالك على الشاشة).

import "./support/dom";

import assert from "node:assert/strict";
import { test } from "node:test";
import { act } from "react";
import { createRoot } from "react-dom/client";

import { DirectedText } from "../src/ui/components/DirectedText";
import { textDirection } from "../src/ui/textDirection";

test("the direction of a text follows most of its words", () => {
  assert.equal(textDirection("هلا"), "rtl");
  assert.equal(textDirection("hello there"), "ltr");
  assert.equal(textDirection("Python احسب مجموع الأعداد"), "rtl", "one leading English word does not flip an Arabic sentence");
  assert.equal(textDirection("open the file التقرير now please"), "ltr");
  assert.equal(textDirection("احفظ الناتج في outputs/squares.txt و https://example.com/a"), "rtl", "paths, file names and links do not count as words");
  assert.equal(textDirection("7 × 6 = 42"), undefined, "no words, no direction of its own");
  assert.equal(textDirection("7 × 6 = 42", "rtl"), "rtl", "a text without words inherits");
  assert.equal(textDirection("نعم yes"), "rtl", "a tie goes to the first word");
});

test("a user message shows each line in its own language's direction, inheriting for lines without words", () => {
  const host = document.createElement("div");
  host.setAttribute("dir", "rtl");
  document.body.appendChild(host);
  act(() => {
    createRoot(host).render(<DirectedText className="msg msg--user" text={"Python احسب حاصل ضرب 7 في 6\nthen save result.txt\n42\n\nشكرًا"} />);
  });
  const root = host.querySelector(".msg--user");
  assert.equal(root?.getAttribute("dir"), "rtl", "the bubble takes the direction of the whole message");
  const lines = [...(root?.querySelectorAll(".dtext__line") ?? [])];
  assert.deepEqual(lines.map((l) => l.getAttribute("dir")), ["rtl", "ltr", "rtl", "rtl", "rtl"]);
  assert.equal(root?.textContent, "Python احسب حاصل ضرب 7 في 6then save result.txt42شكرًا", "the text is shown as written");
});
