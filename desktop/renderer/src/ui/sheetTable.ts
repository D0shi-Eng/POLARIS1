// قراءة نصّ جدول (مصنّف أو CSV) كما يستخرجه المضيف إلى أوراق وصفوف، ليُعرض جدولًا مرتّبًا لا نصًّا خامًا.
//
// المضيف يستخرج المصنّف بأسطر «# sheet: <الاسم>» تليها صفوف خلاياها مفصولة بـ Tab. قِيس 2026-11-15: لوحة «الملفات» عرضت
// sales_data.xlsx في <pre> فتزحزحت الأعمدة ولم تُقرأ الأرقام.

export interface Sheet {
  readonly name: string;
  readonly rows: readonly (readonly string[])[];
}

/** صفّ CSV بسيط بعلامات اقتباس RFC 4180. */
function csvRow(line: string): string[] {
  const out: string[] = [];
  let cell = "";
  let quoted = false;
  for (let i = 0; i < line.length; i++) {
    const c = line[i];
    if (quoted) {
      if (c === '"' && line[i + 1] === '"') {
        cell += '"';
        i++;
      } else if (c === '"') quoted = false;
      else cell += c;
    } else if (c === '"') quoted = true;
    else if (c === ",") {
      out.push(cell);
      cell = "";
    } else cell += c;
  }
  out.push(cell);
  return out;
}

/** أوراق النصّ. `csv`: الملف CSV (فاصل الفاصلة، ورقة واحدة). صفوف فارغة تُسقط. */
export function parseSheets(text: string, csv: boolean): Sheet[] {
  const sheets: { name: string; rows: string[][] }[] = [];
  for (const raw of text.replace(/\r\n/g, "\n").split("\n")) {
    const header = /^# sheet: (.*)$/.exec(raw);
    if (header !== null) {
      sheets.push({ name: header[1] ?? "", rows: [] });
      continue;
    }
    if (raw.trim() === "") continue;
    if (sheets.length === 0) sheets.push({ name: "", rows: [] });
    sheets[sheets.length - 1]!.rows.push(csv ? csvRow(raw) : raw.split("\t"));
  }
  return sheets;
}

/** خلية عددية تُعرض بفواصل الآلاف («1691000» ⇒ «1,691,000»)؛ الصيغ والنصوص كما هي. */
export function displayCell(value: string): string {
  const trimmed = value.trim();
  if (!/^-?\d+(\.\d+)?$/.test(trimmed)) return value;
  const [whole = "", fraction] = trimmed.split(".");
  const grouped = whole.replace(/\B(?=(\d{3})+(?!\d))/g, ",");
  return fraction === undefined ? grouped : `${grouped}.${fraction}`;
}

/** «B12» ⇒ [صفّ 11، عمود 1] بدءًا من الصفر. */
function cellRef(ref: string): [number, number] | null {
  const m = /^\$?([A-Z]{1,3})\$?(\d{1,6})$/.exec(ref.trim().toUpperCase());
  if (m === null) return null;
  let col = 0;
  for (const ch of m[1]!) col = col * 26 + (ch.charCodeAt(0) - 64);
  return [Number(m[2]) - 1, col - 1];
}

/**
 * قيم صيغ بسيطة للعرض فقط: `=SUM(B2:B13)` و`=C2-B2` و`=C2+B2`. المصنّف يُكتب بصيغ بلا قيم مخبّأة فيعرض الاستخراج الصيغة نفسها
 * («=SUM(B2:B13)») مكان المجموع (قِيس 2026-11-15). ما لا يُفهم يبقى كما هو؛ الملف نفسه لا يتغيّر.
 */
export function resolveFormulas(rows: readonly (readonly string[])[]): string[][] {
  const out = rows.map((r) => [...r]);
  const value = (r: number, c: number, depth: number): number | null => {
    const raw = out[r]?.[c];
    if (raw === undefined) return null;
    if (isNumeric(raw)) return Number(raw.trim());
    return raw.trim().startsWith("=") && depth < 8 ? evaluate(raw.trim().slice(1), depth + 1) : null;
  };
  const evaluate = (formula: string, depth: number): number | null => {
    const sum = /^SUM\(([^:()]+):([^:()]+)\)$/i.exec(formula);
    if (sum !== null) {
      const a = cellRef(sum[1]!);
      const b = cellRef(sum[2]!);
      if (a === null || b === null) return null;
      let total = 0;
      for (let r = Math.min(a[0], b[0]); r <= Math.max(a[0], b[0]); r++) {
        for (let c = Math.min(a[1], b[1]); c <= Math.max(a[1], b[1]); c++) total += value(r, c, depth) ?? 0;
      }
      return total;
    }
    const pair = /^([A-Z$]+\d+)\s*([-+])\s*([A-Z$]+\d+)$/i.exec(formula);
    if (pair !== null) {
      const a = cellRef(pair[1]!);
      const b = cellRef(pair[3]!);
      const x = a === null ? null : value(a[0], a[1], depth);
      const y = b === null ? null : value(b[0], b[1], depth);
      if (x === null || y === null) return null;
      return pair[2] === "-" ? x - y : x + y;
    }
    return null;
  };
  return out.map((row) =>
    row.map((cell) => {
      if (!cell.trim().startsWith("=")) return cell;
      const result = evaluate(cell.trim().slice(1), 0);
      return result === null ? cell : String(Math.round(result * 100) / 100);
    }),
  );
}

/** هل الخلية عدد؟ (للمحاذاة). */
export function isNumeric(value: string): boolean {
  return /^-?\d+(\.\d+)?$/.test(value.trim());
}
