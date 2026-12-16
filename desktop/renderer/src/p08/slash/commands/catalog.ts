// أوامر الفهارس والتنقّل: /help و/agents و/skills و/tools و/mcp و/diagnostics و/settings.
// ما له صفحة في التطبيق يفتحها؛ وما يُلخَّص في سطرين (الوكلاء، الصحّة) يُلخَّص من عمليات القراءة نفسها.

import type { SlashCommand, SlashContext, SlashOutput } from "../registry";

function failed(context: SlashContext, title: string): SlashOutput {
  return { tone: "error", title, lines: [context.t("ui.slash.host_refused")] };
}

const helpCommand: SlashCommand = {
  name: "help",
  aliases: ["commands"],
  summaryKey: "ui.slash.cmd.help",
  scope: "ANY",
  async run(context) {
    const rows = context.registry.list().map((c) => {
      const argument = c.argumentKey === undefined ? "" : ` [${context.t(c.argumentKey)}]`;
      const scope = c.scope === "CONVERSATION" ? ` · ${context.t("ui.slash.help.in_conversation")}` : "";
      return [`/${c.name}${argument}`, `${context.t(c.summaryKey)}${scope}`] as const;
    });
    return { tone: "info", title: context.t("ui.slash.cmd.help"), lines: [context.t("ui.slash.help.keys")], rows };
  },
};

const agentsCommand: SlashCommand = {
  name: "agents",
  summaryKey: "ui.slash.cmd.agents",
  scope: "ANY",
  async run(context, args) {
    const title = context.t("ui.slash.cmd.agents");
    if (args === "open" || context.phase08 === undefined) {
      context.navigate("/agents");
      return null;
    }
    const got = await context.phase08.agentCatalog();
    if (!got.ok) return failed(context, title);
    const { domains, specialists } = got.value;
    return {
      tone: "info",
      title,
      lines: [context.t("ui.slash.agents.summary", { agents: context.number(specialists.length), domains: context.number(domains.length) }), context.t("ui.slash.agents.open")],
      rows: [...domains].sort((a, b) => b.count - a.count).slice(0, 8).map((d) => [context.locale === "ar" ? d.name_ar : d.name_en, context.number(d.count)] as const),
    };
  },
};

function page(name: string, summaryKey: string, path: string, aliases?: readonly string[]): SlashCommand {
  return {
    name,
    summaryKey,
    scope: "ANY",
    ...(aliases === undefined ? {} : { aliases }),
    async run(context) {
      context.navigate(path);
      return null;
    },
  };
}

const diagnosticsCommand: SlashCommand = {
  name: "diagnostics",
  aliases: ["doctor"],
  summaryKey: "ui.slash.cmd.diagnostics",
  scope: "ANY",
  async run(context) {
    const title = context.t("ui.slash.cmd.diagnostics");
    if (context.phase06 === undefined) {
      context.navigate("/diagnostics");
      return null;
    }
    const health = await context.phase06.health();
    if (!health.ok) return failed(context, title);
    const unhealthy = health.value.components.filter((c) => c.state !== "HEALTHY");
    return {
      tone: health.value.overall === "HEALTHY" ? "success" : "error",
      title,
      lines: [context.t("ui.slash.diag.overall", { state: health.value.overall, components: health.value.components.length }), context.t("ui.slash.diag.open")],
      rows: unhealthy.slice(0, 8).map((c) => [`${c.subject} ${c.subject_id}`, `${c.state} · ${c.reason_code}`] as const),
    };
  },
};

export const CATALOG_COMMANDS: readonly SlashCommand[] = [
  helpCommand,
  agentsCommand,
  page("skills", "ui.slash.cmd.skills", "/skills"),
  page("tools", "ui.slash.cmd.tools", "/tools"),
  page("mcp", "ui.slash.cmd.mcp", "/tools"),
  diagnosticsCommand,
  page("settings", "ui.slash.cmd.settings", "/settings", ["config"]),
];
