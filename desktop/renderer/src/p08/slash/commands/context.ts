// أوامر السياق والرموز: /context و/compact و/tokens و/budget. كلها تقرأ أو تكتب عبر عمليات المضيف نفسها التي تُرى في الواجهة.

import type { ContextUsageV1 } from "../../../generated/types/desktop-p08-result-v1";
import type { SlashCommand, SlashContext, SlashOutput } from "../registry";

function failed(context: SlashContext, title: string): SlashOutput {
  return { tone: "error", title, lines: [context.t("ui.slash.host_refused")] };
}

/** سطور قياس السياق المشتركة بين /context و/compact. */
export function usageRows(context: SlashContext, usage: ContextUsageV1): readonly (readonly [string, string])[] {
  return [
    [context.t("ui.slash.ctx.size"), context.t("ui.slash.ctx.size_value", { tokens: context.number(usage.estimated_tokens), bytes: context.number(usage.bytes), messages: usage.messages })],
    [context.t("ui.slash.ctx.budget"), context.t(usage.budget_source === "MODEL_WINDOW" ? "ui.slash.ctx.budget_window" : "ui.slash.ctx.budget_default", { tokens: context.number(usage.budget_tokens) })],
    [context.t("ui.slash.ctx.used"), context.t(`ui.slash.ctx.level.${usage.level.toLowerCase()}`, { percent: usage.percent, auto: usage.auto_compact_percent })],
    ...(usage.last_reported_input_tokens === undefined ? [] : ([[context.t("ui.slash.ctx.reported"), context.number(usage.last_reported_input_tokens)]] as const)),
  ];
}

const contextCommand: SlashCommand = {
  name: "context",
  summaryKey: "ui.slash.cmd.context",
  scope: "CONVERSATION",
  async run(context) {
    const title = context.t("ui.slash.cmd.context");
    if (context.phase08 === undefined || context.missionId === undefined) return failed(context, title);
    const got = await context.phase08.conversationContext(context.missionId);
    if (!got.ok) return failed(context, title);
    const { usage, checkpoints, model_id } = got.value.context;
    const lines: string[] = [];
    if (model_id !== null) lines.push(context.t("ui.slash.ctx.model", { model: model_id }));
    const top = usage.categories.slice(0, 3).map((c) => context.t("ui.slash.ctx.category", { name: context.t(`ui.slash.ctx.cat.${c.category}`), tokens: context.number(Math.ceil(c.bytes / 4)) }));
    if (top.length > 0) lines.push(context.t("ui.slash.ctx.sources", { list: top.join(" · ") }));
    if (usage.duplicate_tool_outputs > 0) lines.push(context.t("ui.slash.ctx.duplicates", { count: usage.duplicate_tool_outputs, tokens: context.number(Math.ceil(usage.duplicate_bytes / 4)) }));
    const active = checkpoints.filter((c) => !c.revoked);
    lines.push(active.length === 0 ? context.t("ui.slash.ctx.no_checkpoints") : context.t("ui.slash.ctx.checkpoints", { count: active.length, last: active[active.length - 1]?.seq ?? 0 }));
    if (usage.level !== "OK") lines.push(context.t("ui.slash.ctx.advice"));
    return { tone: usage.level === "OK" ? "info" : "error", title, lines, rows: usageRows(context, usage) };
  },
};

const compactCommand: SlashCommand = {
  name: "compact",
  summaryKey: "ui.slash.cmd.compact",
  argumentKey: "ui.slash.arg.keep_turns",
  scope: "CONVERSATION",
  async run(context, args) {
    const title = context.t("ui.slash.cmd.compact");
    if (context.phase08 === undefined || context.missionId === undefined) return failed(context, title);
    const keep = args === "" ? 1 : Number.parseInt(args, 10);
    if (!Number.isInteger(keep) || keep < 0 || keep > 5) return { tone: "error", title, lines: [context.t("ui.slash.compact.bad_keep")] };
    const done = await context.phase08.compactConversation(context.missionId, keep);
    if (!done.ok) {
      return { tone: "error", title, lines: [context.t(done.error.code === "CONFLICT" ? "ui.slash.compact.conflict" : "ui.slash.host_refused")] };
    }
    const c = done.value.compaction;
    return {
      tone: "success",
      title,
      lines: [
        context.t("ui.slash.compact.done", { before: context.number(c.before.estimated_tokens), after: context.number(c.after.estimated_tokens), events: c.covered_events, kept: c.kept_turns }),
        context.t("ui.slash.compact.kept"),
        context.t("ui.slash.compact.restore", { seq: c.checkpoint_seq }),
      ],
      rows: usageRows(context, c.after),
    };
  },
};

const restoreCommand: SlashCommand = {
  name: "restore",
  summaryKey: "ui.slash.cmd.restore",
  argumentKey: "ui.slash.arg.checkpoint",
  scope: "CONVERSATION",
  confirmKey: "ui.slash.confirm.restore",
  async run(context, args) {
    const title = context.t("ui.slash.cmd.restore");
    if (context.phase08 === undefined || context.missionId === undefined) return failed(context, title);
    let seq = Number.parseInt(args, 10);
    if (args === "") {
      // بلا رقم: آخر نقطة نافذة.
      const got = await context.phase08.conversationContext(context.missionId);
      const active = got.ok ? got.value.context.checkpoints.filter((c) => !c.revoked) : [];
      seq = active[active.length - 1]?.seq ?? Number.NaN;
    }
    if (!Number.isInteger(seq) || seq < 1) return { tone: "error", title, lines: [context.t("ui.slash.restore.none")] };
    const done = await context.phase08.restoreConversation(context.missionId, seq);
    if (!done.ok) return { tone: "error", title, lines: [context.t("ui.slash.restore.refused")] };
    return { tone: "success", title, lines: [context.t("ui.slash.restore.done", { count: done.value.restore.revoked.length })], rows: usageRows(context, done.value.restore.after) };
  },
};

const tokensCommand: SlashCommand = {
  name: "tokens",
  aliases: ["usage"],
  summaryKey: "ui.slash.cmd.tokens",
  scope: "CONVERSATION",
  async run(context) {
    const title = context.t("ui.slash.cmd.tokens");
    if (context.phase08 === undefined || context.missionId === undefined) return failed(context, title);
    const got = await context.phase08.usageEfficiency(context.missionId);
    if (!got.ok) return failed(context, title);
    const r = got.value.efficiency;
    const rows: (readonly [string, string])[] = [
      [context.t("ui.slash.tok.calls"), context.number(r.model_calls)],
      [context.t("ui.slash.tok.reported"), context.t("ui.slash.tok.in_out", { input: context.number(r.reported_input_tokens), output: context.number(r.reported_output_tokens) })],
      [context.t("ui.slash.tok.saved"), context.number(r.savings.total_tokens)],
    ];
    if (r.unreported_calls > 0) rows.push([context.t("ui.slash.tok.unreported"), context.t("ui.slash.tok.unreported_value", { calls: r.unreported_calls, tokens: context.number(r.estimated_unreported_input_tokens) })]);
    const lines = [
      context.t("ui.slash.tok.savings", { deferred: context.number(r.savings.deferred_tool_tokens), dedup: context.number(r.savings.deduplicated_tokens), compaction: context.number(r.savings.compaction_tokens) }),
      ...r.models.slice(0, 3).map((m) => context.t("ui.slash.tok.model", { model: m.model_id, calls: m.calls, input: context.number(m.input_tokens), output: context.number(m.output_tokens) })),
      ...r.agents.filter((a) => a.agent_id !== "coordinator").slice(0, 3).map((a) => context.t("ui.slash.tok.agent", { agent: a.agent_id, input: context.number(a.input_tokens) })),
      ...r.tools.slice(0, 3).map((tool) => context.t("ui.slash.tok.tool", { tool: tool.tool, calls: tool.calls, tokens: context.number(tool.estimated_tokens) })),
      ...r.waste.slice(0, 3).map((w) => context.t(`ui.slash.tok.waste.${w.kind.toLowerCase()}`, { tokens: context.number(w.estimated_tokens) })),
      context.t("ui.slash.tok.method"),
    ];
    return { tone: "info", title, lines, rows };
  },
};

const budgetCommand: SlashCommand = {
  name: "budget",
  summaryKey: "ui.slash.cmd.budget",
  scope: "ANY",
  async run(context) {
    const title = context.t("ui.slash.cmd.budget");
    if (context.phase06 === undefined) return failed(context, title);
    const got = await context.phase06.listBudgets();
    if (!got.ok) return failed(context, title);
    const budgets = got.value.budgets;
    if (budgets.length === 0) return { tone: "info", title, lines: [context.t("ui.slash.budget.none")] };
    return {
      tone: budgets.some((b) => b.usage.state === "EXCEEDED" || b.usage.state === "AT_LIMIT") ? "error" : "info",
      title,
      lines: [context.t("ui.slash.budget.manage")],
      rows: budgets.slice(0, 8).map((b) => [`${b.budget.scope} · ${b.budget.dimension}`, context.t("ui.slash.budget.row", { used: b.used_display, limit: b.limit_display, state: b.usage.state })] as const),
    };
  },
};

export const CONTEXT_COMMANDS: readonly SlashCommand[] = [contextCommand, compactCommand, restoreCommand, tokensCommand, budgetCommand];
