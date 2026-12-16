// السجلّ المدمج: أوامر POLARIS بمجموعاتها. أمر جديد يُضاف بمجموعته هنا أو بـ`register` من أيّ مكان آخر، دون مسّ المُنشئ.

import { CATALOG_COMMANDS } from "./commands/catalog";
import { CONTEXT_COMMANDS } from "./commands/context";
import { SESSION_COMMANDS } from "./commands/session";
import { SlashRegistry } from "./registry";

export function builtinSlashRegistry(): SlashRegistry {
  const registry = new SlashRegistry();
  for (const command of [...CATALOG_COMMANDS, ...CONTEXT_COMMANDS, ...SESSION_COMMANDS]) registry.register(command);
  return registry;
}

export { parseSlash, slashQuery, unavailableReason, SlashRegistry } from "./registry";
export type { SlashCommand, SlashContext, SlashOutput } from "./registry";
