// سجلّ أوامر الشرطة المائلة (2026-12-16): الأوامر تُسجَّل هنا ولا يعرف المُنشئ أيًّا منها بالاسم.
//
// إضافة أمر = تعريف واحد يُمرَّر إلى `register`؛ لا تغيير في المُنشئ ولا في القائمة. الأمر لا يملك صلاحية: ما يفعله نداء
// عملية IPC عادية يتحقّق منها المضيف كما يتحقّق من أيّ نداء من الواجهة. نطاق الأمر وتأكيده يُفرضان هنا قبل تشغيله.

import type { Phase02Client } from "../../ipc/p02-client";
import type { Phase03Client } from "../../ipc/p03-client";
import type { Phase06Client } from "../../ipc/p06-client";
import type { Phase08Client } from "../../ipc/p08-client";

/** نتيجة أمر كما تُعرض تحت المُنشئ. الأسطر نصوص مترجمة جاهزة؛ الصفوف (اسم، قيمة) لجداول قصيرة. */
export interface SlashOutput {
  readonly tone: "info" | "success" | "error";
  readonly title: string;
  readonly lines: readonly string[];
  readonly rows?: readonly (readonly [string, string])[];
}

/** ما يتاح للأمر عند تشغيله. لا شيء هنا يتجاوز ما تتيحه الواجهة نفسها للمستخدم. */
export interface SlashContext {
  t(key: string, vars?: Readonly<Record<string, string | number>>): string;
  /** رقم بصيغة لغة الواجهة. */
  number(value: number): string;
  /** لغة الواجهة (لاختيار الاسم العربي أو الإنجليزي من الفهارس). */
  readonly locale: string;
  /** دور في المحادثة المفتوحة، إن كان المُنشئ داخل محادثة. */
  readonly missionId?: string | undefined;
  readonly phase02?: Phase02Client | undefined;
  readonly phase03: Phase03Client;
  readonly phase06?: Phase06Client | undefined;
  readonly phase08?: Phase08Client | undefined;
  navigate(path: string): void;
  /** دور يعمل الآن، وإيقافه. */
  readonly running?: { readonly canStop: boolean; stop(): void } | undefined;
  /** يفرغ المُنشئ من النصّ والمرفقات. */
  clearComposer(): void;
  /** يجعل نموذجًا اختيار المُنشئ للرسائل التالية (لـ/model)، فلا يغلبه اختيار القائمة أعلى الصفحة. */
  selectModel?(modelId: string): void;
  /** يرسل رسالة كما لو كتبها المستخدم (لـ/retry). يعيد هل قُبلت. */
  sendMessage(text: string): Promise<boolean>;
  readonly registry: SlashRegistry;
}

export type SlashScope = "ANY" | "CONVERSATION";

export interface SlashCommand {
  /** الاسم بلا الشرطة: حروف لاتينية صغيرة وأرقام وشرطة. */
  readonly name: string;
  readonly aliases?: readonly string[];
  /** مفتاح ترجمة الوصف المختصر في القائمة. */
  readonly summaryKey: string;
  /** مفتاح ترجمة وسيط الأمر إن قبل وسيطًا (يظهر في القائمة وفي /help). */
  readonly argumentKey?: string;
  /** CONVERSATION: يحتاج محادثة مفتوحة (السياق والرموز والإيقاف...). */
  readonly scope: SlashScope;
  /** أمر يغيّر حالة لا يُستعاد بنقرة: يُسأل المستخدم قبل تشغيله بهذا النصّ. */
  readonly confirmKey?: string;
  run(context: SlashContext, args: string): Promise<SlashOutput | null>;
}

const NAME = /^[a-z][a-z0-9-]{0,31}$/;

export class SlashRegistry {
  private readonly commands: SlashCommand[] = [];

  register(command: SlashCommand): this {
    for (const name of [command.name, ...(command.aliases ?? [])]) {
      if (!NAME.test(name)) throw new Error(`invalid slash command name: ${name}`);
      if (this.find(name) !== undefined) throw new Error(`duplicate slash command: ${name}`);
    }
    this.commands.push(command);
    return this;
  }

  list(): readonly SlashCommand[] {
    return [...this.commands].sort((a, b) => a.name.localeCompare(b.name));
  }

  find(name: string): SlashCommand | undefined {
    const wanted = name.toLowerCase();
    return this.commands.find((c) => c.name === wanted || (c.aliases ?? []).includes(wanted));
  }

  /**
   * ما يطابق ما كُتب بعد الشرطة: بداية الاسم أولًا، ثم بداية اسم بديل، ثم احتواء في الاسم أو الوصف المترجم. بلا نصّ: الكلّ.
   */
  suggest(query: string, describe: (command: SlashCommand) => string): readonly SlashCommand[] {
    const q = query.trim().toLowerCase();
    if (q === "") return this.list();
    const rank = (c: SlashCommand): number => {
      if (c.name.startsWith(q)) return 0;
      if ((c.aliases ?? []).some((a) => a.startsWith(q))) return 1;
      if (c.name.includes(q)) return 2;
      if (describe(c).toLowerCase().includes(q)) return 3;
      return -1;
    };
    return this.list()
      .map((c) => [c, rank(c)] as const)
      .filter(([, r]) => r >= 0)
      .sort((a, b) => a[1] - b[1] || a[0].name.localeCompare(b[0].name))
      .map(([c]) => c);
  }
}

/** ما كُتب في المُنشئ إن كان أمرًا: الاسم والوسيط. لا شيء لنصّ عادي (ومنه مسار يبدأ بشرطة: `/home/...` ليس اسم أمر). */
export function parseSlash(text: string): { readonly name: string; readonly args: string } | null {
  const match = /^\/([a-z][a-z0-9-]*)(?:\s+([\s\S]*))?$/i.exec(text.trim());
  if (match === null || match[1] === undefined) return null;
  return { name: match[1].toLowerCase(), args: (match[2] ?? "").trim() };
}

/** الجزء الذي يُبحث به في القائمة: ما بعد الشرطة ما دام المستخدم لم يكتب مسافة بعد. */
export function slashQuery(text: string): string | null {
  const match = /^\/([a-z0-9-]*)$/i.exec(text);
  return match === null ? null : (match[1] ?? "");
}

/** سبب تعذّر تشغيل أمر هنا، أو لا شيء. */
export function unavailableReason(command: SlashCommand, context: Pick<SlashContext, "missionId">): string | null {
  if (command.scope === "CONVERSATION" && context.missionId === undefined) return "ui.slash.needs_conversation";
  return null;
}
