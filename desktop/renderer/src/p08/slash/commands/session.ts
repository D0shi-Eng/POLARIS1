// أوامر الجلسة: /status و/stop و/retry و/clear و/reset و/model.
//
// /reset يطوي كل أدوار المحادثة في نقطة استعادة (يُستعاد بـ/restore)، فيبدأ الدور التالي من ملخّص وحده؛ يُسأل المستخدم قبله.
// /stop يوقف دورًا يعمل، ويُسأل قبله كذلك. /clear يبدأ محادثة جديدة ولا يحذف شيئًا.

import { usable } from "../../../ui/components/ModelPicker";
import type { SlashCommand, SlashContext, SlashOutput } from "../registry";
import { usageRows } from "./context";

function failed(context: SlashContext, title: string, key = "ui.slash.host_refused"): SlashOutput {
  return { tone: "error", title, lines: [context.t(key)] };
}

/** آخر دور في المحادثة: ما ترثه رسالة المتابعة التالية. */
async function lastTurn(context: SlashContext) {
  if (context.phase08 === undefined || context.missionId === undefined) return null;
  const got = await context.phase08.getConversation(context.missionId);
  if (!got.ok) return null;
  const turns = got.value.conversation.turns;
  return turns[turns.length - 1] ?? null;
}

const statusCommand: SlashCommand = {
  name: "status",
  summaryKey: "ui.slash.cmd.status",
  scope: "CONVERSATION",
  async run(context) {
    const title = context.t("ui.slash.cmd.status");
    const turn = await lastTurn(context);
    if (turn === null || context.phase08 === undefined || context.missionId === undefined) return failed(context, title);
    const ctx = await context.phase08.conversationContext(context.missionId);
    const rows: (readonly [string, string])[] = [
      [context.t("ui.slash.status.turn"), context.t("ui.slash.status.turn_value", { seq: turn.seq + 1, state: turn.state })],
      [context.t("ui.slash.status.proof"), turn.completion_proof_status],
      [context.t("ui.slash.status.model"), ctx.ok ? (ctx.value.context.model_id ?? context.t("ui.slash.status.default_model")) : (turn.model_id ?? context.t("ui.slash.status.default_model"))],
      [context.t("ui.slash.status.running"), context.t(context.running === undefined ? "ui.slash.no" : "ui.slash.yes")],
      ...(ctx.ok ? usageRows(context, ctx.value.context.usage) : []),
    ];
    const lines = turn.failure_reason === undefined ? [] : [context.t("ui.slash.status.failure", { reason: turn.failure_reason })];
    return { tone: "info", title, lines, rows };
  },
};

const stopCommand: SlashCommand = {
  name: "stop",
  summaryKey: "ui.slash.cmd.stop",
  scope: "CONVERSATION",
  confirmKey: "ui.slash.confirm.stop",
  async run(context) {
    const title = context.t("ui.slash.cmd.stop");
    if (context.running === undefined) return { tone: "info", title, lines: [context.t("ui.slash.stop.idle")] };
    if (!context.running.canStop) return failed(context, title, "ui.slash.stop.cannot");
    context.running.stop();
    return { tone: "success", title, lines: [context.t("ui.slash.stop.sent")] };
  },
};

const retryCommand: SlashCommand = {
  name: "retry",
  summaryKey: "ui.slash.cmd.retry",
  scope: "CONVERSATION",
  async run(context) {
    const title = context.t("ui.slash.cmd.retry");
    if (context.running !== undefined) return failed(context, title, "ui.slash.retry.busy");
    const turn = await lastTurn(context);
    if (turn === null || turn.message.trim() === "") return failed(context, title, "ui.slash.retry.nothing");
    const sent = await context.sendMessage(turn.message);
    return sent ? null : failed(context, title);
  },
};

const clearCommand: SlashCommand = {
  name: "clear",
  aliases: ["new"],
  summaryKey: "ui.slash.cmd.clear",
  scope: "ANY",
  async run(context) {
    context.clearComposer();
    if (context.missionId !== undefined) context.navigate("/");
    return null;
  },
};

const resetCommand: SlashCommand = {
  name: "reset",
  summaryKey: "ui.slash.cmd.reset",
  scope: "CONVERSATION",
  confirmKey: "ui.slash.confirm.reset",
  async run(context) {
    const title = context.t("ui.slash.cmd.reset");
    if (context.phase08 === undefined || context.missionId === undefined) return failed(context, title);
    const done = await context.phase08.compactConversation(context.missionId, 0);
    if (!done.ok) return failed(context, title, done.error.code === "CONFLICT" ? "ui.slash.compact.conflict" : "ui.slash.host_refused");
    context.clearComposer();
    return { tone: "success", title, lines: [context.t("ui.slash.reset.done"), context.t("ui.slash.compact.restore", { seq: done.value.compaction.checkpoint_seq })], rows: usageRows(context, done.value.compaction.after) };
  },
};

const modelCommand: SlashCommand = {
  name: "model",
  summaryKey: "ui.slash.cmd.model",
  argumentKey: "ui.slash.arg.model",
  scope: "ANY",
  async run(context, args) {
    const title = context.t("ui.slash.cmd.model");
    if (context.phase02 === undefined) return failed(context, title);
    const listed = await context.phase02.listModels({});
    if (!listed.ok) return failed(context, title);
    const models = listed.value.models.filter(usable);
    if (args === "") {
      if (models.length === 0) return { tone: "error", title, lines: [context.t("ui.slash.model.none")] };
      return { tone: "info", title, lines: [context.t(context.missionId === undefined ? "ui.slash.model.pick_home" : "ui.slash.model.pick")], rows: models.slice(0, 12).map((m) => [m.model_id, m.display_name.value ?? m.provider_model_id] as const) };
    }
    const chosen = models.find((m) => m.model_id === args);
    if (chosen === undefined) return failed(context, title, "ui.slash.model.unknown");
    const turn = await lastTurn(context);
    if (turn === null || context.phase08 === undefined) return failed(context, title, "ui.slash.needs_conversation");
    // المتابعة ترث نموذج آخر دور: تثبيته عليه يجعل الأدوار التالية تعمل به.
    const set = await context.phase08.setMissionModel(turn.mission_id, chosen.model_id);
    if (!set.ok) return failed(context, title);
    // المُنشئ يضع النموذج المختار في القائمة على كل دور يرسله؛ /model يصير اختياره، وإلا غلبه ذلك الاختيار.
    context.selectModel?.(chosen.model_id);
    return { tone: "success", title, lines: [context.t("ui.slash.model.set", { model: chosen.model_id })] };
  },
};

export const SESSION_COMMANDS: readonly SlashCommand[] = [statusCommand, stopCommand, retryCommand, clearCommand, resetCommand, modelCommand];
