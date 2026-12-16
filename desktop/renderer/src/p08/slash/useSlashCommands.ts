// حالة أوامر الشرطة المائلة في المُنشئ: القائمة (بحث، تنقّل بلوحة المفاتيح، إكمال)، والتشغيل، والتأكيد، والنتيجة.
// المُنشئ يمرّر نصّه وأفعاله؛ لا يعرف أيّ أمر بالاسم.

import { useMemo, useState, type KeyboardEvent } from "react";

import { useTranslator } from "../../app/context";
import { formatNumber } from "../../localization/format";
import { builtinSlashRegistry } from "./index";
import { parseSlash, slashQuery, unavailableReason, type SlashCommand, type SlashContext, type SlashOutput, type SlashRegistry } from "./registry";

export type SlashEnvironment = Omit<SlashContext, "registry" | "t" | "number" | "locale">;

export interface SlashMenuItem {
  readonly command: SlashCommand;
  /** مفتاح سبب التعذّر هنا، أو لا شيء. */
  readonly unavailableKey: string | null;
}

export type SlashPanelState =
  | { readonly kind: "IDLE" }
  | { readonly kind: "RUNNING"; readonly name: string }
  | { readonly kind: "CONFIRM"; readonly command: SlashCommand; readonly args: string }
  | { readonly kind: "OUTPUT"; readonly output: SlashOutput };

export interface SlashController {
  readonly open: boolean;
  readonly items: readonly SlashMenuItem[];
  readonly active: number;
  setActive(index: number): void;
  pick(command: SlashCommand): void;
  /** يعالج مفتاحًا في المُنشئ إن كان للقائمة. يعيد هل عالجه. */
  onKeyDown(event: KeyboardEvent<HTMLTextAreaElement>): boolean;
  /** نصّ يُرسل: إن كان أمرًا معروفًا شُغّل ولم يُرسل. يعيد هل كان أمرًا. */
  trySubmit(text: string): boolean;
  readonly panel: SlashPanelState;
  confirm(): void;
  dismiss(): void;
}

let shared: SlashRegistry | null = null;
/** السجلّ المدمج واحد للتطبيق كله؛ `register` عليه يضيف أمرًا لكل مُنشئ. */
export function slashRegistry(): SlashRegistry {
  shared ??= builtinSlashRegistry();
  return shared;
}

export function useSlashCommands(text: string, setText: (value: string) => void, environment: SlashEnvironment, registry: SlashRegistry = slashRegistry()): SlashController {
  const translator = useTranslator();
  const [active, setActive] = useState(0);
  const [dismissedFor, setDismissedFor] = useState<string | null>(null);
  const [panel, setPanel] = useState<SlashPanelState>({ kind: "IDLE" });

  const context: SlashContext = {
    ...environment,
    registry,
    t: (key, vars) => translator.t(key, vars),
    number: (value) => formatNumber(translator.locale, value),
    locale: translator.locale,
  };

  const query = slashQuery(text);
  const items = useMemo<readonly SlashMenuItem[]>(
    () => (query === null ? [] : registry.suggest(query, (c) => translator.t(c.summaryKey)).map((command) => ({ command, unavailableKey: unavailableReason(command, environment) }))),
    // القائمة تتبع ما كُتب ونطاق المحادثة.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [query, environment.missionId, registry, translator],
  );
  const open = query !== null && dismissedFor !== text && items.length > 0;
  const current = Math.min(active, Math.max(0, items.length - 1));

  async function execute(command: SlashCommand, args: string): Promise<void> {
    setPanel({ kind: "RUNNING", name: command.name });
    try {
      const output = await command.run(context, args);
      setPanel(output === null ? { kind: "IDLE" } : { kind: "OUTPUT", output });
    } catch {
      // أمر رمى استثناءً لا يُسقط المُنشئ: يُقال إنه فشل.
      setPanel({ kind: "OUTPUT", output: { tone: "error", title: `/${command.name}`, lines: [translator.t("ui.slash.failed")] } });
    }
  }

  function start(command: SlashCommand, args: string): void {
    setText("");
    setActive(0);
    const reason = unavailableReason(command, environment);
    if (reason !== null) {
      setPanel({ kind: "OUTPUT", output: { tone: "error", title: `/${command.name}`, lines: [translator.t(reason)] } });
      return;
    }
    if (command.confirmKey !== undefined) {
      setPanel({ kind: "CONFIRM", command, args });
      return;
    }
    void execute(command, args);
  }

  function pick(command: SlashCommand): void {
    // أمر يأخذ وسيطًا: يُكمل اسمه ويبقى المؤشّر لكتابة الوسيط.
    if (command.argumentKey !== undefined) {
      setText(`/${command.name} `);
      return;
    }
    start(command, "");
  }

  return {
    open,
    items,
    active: current,
    setActive,
    pick,
    onKeyDown(event) {
      if (!open) return false;
      const move = (delta: number) => setActive((current + delta + items.length) % items.length);
      switch (event.key) {
        case "ArrowDown":
          move(1);
          break;
        case "ArrowUp":
          move(-1);
          break;
        case "Tab":
        case "Enter": {
          if (event.key === "Enter" && (event.shiftKey || event.nativeEvent.isComposing)) return false;
          const item = items[current];
          if (item === undefined) return false;
          if (event.key === "Tab") setText(`/${item.command.name}${item.command.argumentKey === undefined ? "" : " "}`);
          // الاسم مكتوب كاملًا: ينفَّذ بلا وسيط (الوسيط اختياري)؛ وإلا يُكمل أو يُنفَّذ بحسب الأمر.
          else if (query === item.command.name) start(item.command, "");
          else pick(item.command);
          break;
        }
        case "Escape":
          setDismissedFor(text);
          break;
        default:
          return false;
      }
      event.preventDefault();
      return true;
    },
    trySubmit(value) {
      const parsed = parseSlash(value);
      if (parsed === null) return false;
      const command = registry.find(parsed.name);
      // اسم غير معروف رسالة عادية (قد يكون مسارًا أو نصًّا يبدأ بشرطة).
      if (command === undefined) return false;
      start(command, parsed.args);
      return true;
    },
    panel,
    confirm() {
      if (panel.kind === "CONFIRM") void execute(panel.command, panel.args);
    },
    dismiss() {
      setPanel({ kind: "IDLE" });
    },
  };
}
