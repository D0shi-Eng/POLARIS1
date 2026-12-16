// أوامر الشرطة المائلة في المُنشئ (2026-12-16): السجلّ والتحليل وحدهما، ثم عبر الواجهة كاملة على بديل المضيف (TEST FIXTURE).
//
// ما تثبته:
//   ١ — السجلّ يرفض الاسم المكرّر والاسم غير الصالح، ويرتّب الاقتراحات، ونصّ يبدأ بشرطة ليس أمرًا إلا باسم مسجَّل.
//   ٢ — «/» تفتح قائمة قابلة للبحث والتنقّل بلوحة المفاتيح، وEnter ينفّذ الأمر المختار ولا يرسل رسالة.
//   ٣ — /context و/compact و/restore و/tokens تعرض ما قاله المضيف، والضغط ينشئ نقطة استعادة يلغيها /restore.
//   ٤ — /reset يُسأل عنه قبل تنفيذه، والإلغاء لا يرسل شيئًا؛ وأمر المحادثة خارجها يقول ذلك ولا يبلغ المضيف.

import "./support/dom";

import assert from "node:assert/strict";
import { test } from "node:test";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";

import { AppRoot } from "../src/app/AppRoot";
import { NavigationProvider, TranslatorProvider } from "../src/app/context";
import { Phase02Client } from "../src/ipc/p02-client";
import type { Transport } from "../src/ipc/transport";
import { Composer } from "../src/screens/p08/Composer";
import { DesktopIpcClient } from "../src/ipc/client";
import { Phase03Client } from "../src/ipc/p03-client";
import { Phase04Client } from "../src/ipc/p04-client";
import { Phase08Client } from "../src/ipc/p08-client";
import { createTranslator } from "../src/localization/translate";
import { builtinSlashRegistry, parseSlash, slashQuery, SlashRegistry, type SlashCommand } from "../src/p08/slash";
import { resetDocument } from "./support/dom";
import { IDENTITY } from "./support/fake-host";
import { modelView } from "./support/fake-p02-host";
import { fakePhase08Host, P08_IDS, type FakePhase08Log, type FakePhase08Options } from "./support/fake-p08-host";

const en = createTranslator("en");
const ar = createTranslator("ar");

async function settle(rounds = 8): Promise<void> {
  for (let index = 0; index < rounds; index += 1) {
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
  }
}

async function mount(path: string, options: FakePhase08Options = {}): Promise<{ log: FakePhase08Log; unmount(): void }> {
  const container = resetDocument();
  const root: Root = createRoot(container);
  const { transport, log } = fakePhase08Host(options);
  const { memoryLocation } = await import("../src/routes/location");
  await act(async () => {
    root.render(
      <AppRoot
        client={new DesktopIpcClient({ transport, identity: IDENTITY })}
        phase03={new Phase03Client({ transport, identity: IDENTITY })}
        phase04={new Phase04Client({ transport, identity: IDENTITY })}
        phase08={new Phase08Client({ transport, identity: IDENTITY })}
        location={memoryLocation(path)}
      />,
    );
  });
  await settle();
  return { log, unmount: () => act(() => root.unmount()) };
}

function input(): HTMLTextAreaElement {
  const el = document.getElementById("composer-input");
  assert.ok(el instanceof HTMLTextAreaElement, "no composer");
  return el;
}

async function typeInto(value: string): Promise<void> {
  const el = input();
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")?.set?.call(el, value);
    el.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await settle(2);
}

async function key(name: string): Promise<void> {
  await act(async () => {
    input().dispatchEvent(new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true }));
  });
  await settle();
}

function panel(): string {
  return document.querySelector(".slash-panel")?.textContent ?? "";
}

function menuNames(): string[] {
  return [...document.querySelectorAll(".slash-menu__name")].map((n) => n.textContent ?? "");
}

test("SLASH-001 the registry refuses duplicates and bad names, ranks suggestions, and parses only real commands", () => {
  const registry = builtinSlashRegistry();
  const names = registry.list().map((c) => c.name);
  for (const required of ["help", "compact", "context", "tokens", "budget", "model", "agents", "skills", "tools", "mcp", "status", "clear", "reset", "stop", "retry", "diagnostics", "settings"]) {
    assert.ok(names.includes(required), `/${required} is not registered`);
  }
  const extra: SlashCommand = { name: "compact", summaryKey: "x", scope: "ANY", run: async () => null };
  assert.throws(() => registry.register(extra), /duplicate/);
  assert.throws(() => new SlashRegistry().register({ ...extra, name: "Bad Name" }), /invalid/);
  // إضافة أمر بلا مسّ المُنشئ: التسجيل وحده يكفي ليظهر في البحث.
  const custom = new SlashRegistry().register({ name: "hello", summaryKey: "ui.slash.cmd.help", scope: "ANY", run: async () => null });
  assert.deepEqual(custom.suggest("hel", () => "").map((c) => c.name), ["hello"]);
  // البداية أولًا ثم الاحتواء ثم الوصف.
  const ranked = registry.suggest("co", (c) => en.t(c.summaryKey)).map((c) => c.name);
  assert.deepEqual(ranked.slice(0, 2), ["compact", "context"]);
  assert.ok(registry.suggest("window", (c) => en.t(c.summaryKey)).some((c) => c.name === "context"), "search reaches the description");
  assert.equal(registry.find("usage")?.name, "tokens", "an alias resolves to its command");
  assert.deepEqual(parseSlash("/compact 2"), { name: "compact", args: "2" });
  assert.equal(parseSlash("/home/user/file.txt is broken"), null, "a path is not a command");
  assert.equal(parseSlash("please /compact"), null);
  assert.equal(slashQuery("/co"), "co");
  assert.equal(slashQuery("/compact 1"), null, "the menu closes once an argument is typed");
  // كل أمر له وصف بالعربية والإنجليزية.
  for (const c of registry.list()) {
    assert.ok(en.has(c.summaryKey) && ar.has(c.summaryKey), `${c.name} has no summary in both languages`);
    if (c.confirmKey !== undefined) assert.ok(en.has(c.confirmKey) && ar.has(c.confirmKey));
  }
});

test("SLASH-002 typing / opens a searchable menu; arrows move, Enter runs the chosen command and sends no message", async () => {
  const mounted = await mount(`/missions/${P08_IDS.MISSION}`);
  try {
    await typeInto("/");
    assert.ok(document.getElementById("composer-slash-menu") !== null, "the menu did not open");
    assert.equal(input().getAttribute("aria-expanded"), "true");
    assert.ok(menuNames().length >= 17);
    await typeInto("/con");
    assert.deepEqual(menuNames().slice(0, 1), ["/context"]);
    await key("Enter");
    assert.equal(input().value, "", "the command text was not cleared");
    assert.ok(mounted.log.operations.includes("conversation.context"), "/context did not ask the host");
    assert.ok(!mounted.log.operations.includes("conversation.continue"), "a command was sent as a message");
    assert.ok(panel().includes("32,768"), `the window is not shown: ${panel()}`);
    // Esc يغلق القائمة دون أن يمسح النصّ.
    await typeInto("/to");
    await key("Escape");
    assert.equal(document.getElementById("composer-slash-menu"), null);
    assert.equal(input().value, "/to");
    // Tab يكمل الاسم، والأسهم تتنقّل.
    await typeInto("/");
    await key("ArrowDown");
    assert.equal(document.querySelector(".slash-menu__item.is-active .slash-menu__name")?.textContent, menuNames()[1]);
  } finally {
    mounted.unmount();
  }
});

test("SLASH-003 /compact folds the context into a checkpoint that /restore undoes; /tokens shows measured savings", async () => {
  const mounted = await mount(`/missions/${P08_IDS.MISSION}`);
  try {
    await typeInto("/compact 2");
    await key("Enter");
    const compact = mounted.log.payloads[mounted.log.operations.lastIndexOf("conversation.compact")];
    assert.equal(compact?.["keep_turns"], 2);
    assert.match(panel(), /30,000 → 2,000 tokens/);
    assert.match(panel(), /\/restore 20/);
    await typeInto("/compact 9");
    await key("Enter");
    assert.ok(panel().includes(en.t("ui.slash.compact.bad_keep")), "an out-of-range argument was not refused locally");
    await typeInto("/restore");
    await key("Enter");
    assert.ok(panel().includes(en.t("ui.slash.confirm.restore")), "restore asks for confirmation first");
    assert.ok(!mounted.log.operations.includes("conversation.restore"), "restore ran before it was confirmed");
    const run = [...document.querySelectorAll(".slash-panel button")].find((b) => b.textContent === en.t("ui.slash.confirm_yes"));
    await act(async () => (run as HTMLButtonElement).click());
    await settle();
    const restore = mounted.log.payloads[mounted.log.operations.lastIndexOf("conversation.restore")];
    assert.equal(restore?.["checkpoint_seq"], 20, "restore without a number takes the latest active checkpoint");
    assert.ok(panel().includes(en.t("ui.slash.restore.done", { count: 1 })));
    await typeInto("/tokens");
    await key("Enter");
    assert.ok(mounted.log.operations.includes("usage.efficiency"));
    assert.match(panel(), /10,700/);
    assert.match(panel(), /deferred tools ≈ 9,600/);
  } finally {
    mounted.unmount();
  }
});

test("SLASH-004 /reset waits for confirmation and Cancel sends nothing; a conversation command outside a conversation says so", async () => {
  const mounted = await mount(`/missions/${P08_IDS.MISSION}`);
  try {
    await typeInto("/reset");
    await key("Enter");
    assert.ok(panel().includes(en.t("ui.slash.confirm.reset")));
    const cancel = [...document.querySelectorAll(".slash-panel button")].find((b) => b.textContent === en.t("ui.slash.confirm_no"));
    await act(async () => (cancel as HTMLButtonElement).click());
    await settle();
    assert.ok(!mounted.log.operations.includes("conversation.compact"), "cancel still ran the reset");
    assert.equal(document.querySelector(".slash-panel"), null);
  } finally {
    mounted.unmount();
  }
  const home = await mount("/");
  try {
    await typeInto("/");
    const unavailable = [...document.querySelectorAll(".slash-menu__item.is-unavailable .slash-menu__name")].map((n) => (n.textContent ?? "").split(" ")[0]);
    assert.ok(unavailable.includes("/compact") && unavailable.includes("/tokens") && !unavailable.includes("/help"), "conversation commands are not marked unavailable on Home");
    await typeInto("/compact");
    await key("Enter");
    assert.ok(panel().includes(en.t("ui.slash.needs_conversation")));
    assert.ok(!home.log.operations.includes("conversation.compact"));
    // /help يعمل في كل مكان ويسرد الأوامر.
    await typeInto("/help");
    await key("Enter");
    assert.ok(panel().includes("/compact [turns to keep]"), panel());
    // نصّ يبدأ بشرطة ليس اسم أمر يبقى رسالة عادية في المربع (لا يُبتلع).
    await typeInto("/etc/hosts looks wrong");
    assert.equal(document.getElementById("composer-slash-menu"), null);
  } finally {
    home.unmount();
  }
});

test("SLASH-005 a conflict from the host is shown, not swallowed", async () => {
  const mounted = await mount(`/missions/${P08_IDS.MISSION}`, { contextBusy: true });
  try {
    await typeInto("/compact");
    await key("Enter");
    assert.ok(panel().includes(en.t("ui.slash.compact.conflict")), panel());
    assert.equal(document.querySelector(".slash-panel")?.getAttribute("role"), "alert");
  } finally {
    mounted.unmount();
  }
});

test("SLASH-006 /model wins over the model picked above the conversation for the next turns, until the picker changes", async () => {
  const { transport: p08, log } = fakePhase08Host();
  // TEST FIXTURE: قائمة نماذج من بديل Phase-02، وكل ما عداها من بديل Phase-08.
  const transport: Transport = {
    async send(envelope: unknown): Promise<unknown> {
      const request = envelope as Record<string, unknown>;
      if (request["operation"] !== "model.list") return p08.send(envelope);
      log.operations.push("model.list");
      log.payloads.push({});
      const models = ["lm-studio:a", "lm-studio:b"].map((id) => modelView({ id, provider: "lm-studio", name: id, enabled: true }, undefined));
      return { contract_version: "1.7", protocol_version: "1.7", message_type: "RESPONSE", message_id: "9e8d7c6b-5a49-4382-b170-6f5e4d3c2b1c", request_id: request["message_id"], causation_id: request["message_id"], correlation_id: request["correlation_id"], session_id: "7a5a2c22-1cbb-4a41-9a8f-7b1c2d3e4f50", caller_identity: { caller_type: "CORE_UI", principal_id: "1c9d6f2a-4b3e-4d21-9c7a-2e5f8b1d4a60", trust_tier: "TIER_2_UNTRUSTED", session_id: "7a5a2c22-1cbb-4a41-9a8f-7b1c2d3e4f50" }, timestamp: "2026-09-25T00:00:00Z", result: { models, preferences: {} } };
    },
  };
  const container = resetDocument();
  const root: Root = createRoot(container);
  const render = async (picked: string) => {
    await act(async () => {
      root.render(
        <TranslatorProvider translator={en}>
          <NavigationProvider navigation={{ navigate: () => undefined } as never}>
            <Composer
              phase02={new Phase02Client({ transport, identity: IDENTITY })}
              phase03={new Phase03Client({ transport, identity: IDENTITY })}
              phase08={new Phase08Client({ transport, identity: IDENTITY })}
              modelId={picked}
              followUp={{ missionId: P08_IDS.MISSION }}
            />
          </NavigationProvider>
        </TranslatorProvider>,
      );
    });
    await settle();
  };
  const lastModelSet = () => log.payloads[log.operations.lastIndexOf("mission.model.set")]?.["model_id"];
  try {
    await render("lm-studio:a");
    await typeInto("/model lm-studio:b");
    await key("Enter");
    assert.ok(panel().includes(en.t("ui.slash.model.set", { model: "lm-studio:b" })), panel());
    await typeInto("next step");
    await key("Enter");
    assert.ok(log.operations.includes("conversation.continue"));
    assert.equal(lastModelSet(), "lm-studio:b", "the header's model overrode the one chosen with /model");
    // اختيار جديد من القائمة يعيد لها الكلمة.
    await render("lm-studio:a2");
    await typeInto("another step");
    await key("Enter");
    assert.equal(lastModelSet(), "lm-studio:a2");
  } finally {
    act(() => root.unmount());
  }
});
