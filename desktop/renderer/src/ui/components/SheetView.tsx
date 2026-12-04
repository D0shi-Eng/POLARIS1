// مصنّف أو CSV جدولًا مرتّبًا في كل معاينة: لكل ورقة عنوانها، والصفّ الأول رأسًا، والأعداد بفواصل الآلاف ومحاذاة ثابتة،
// وقيم الصيغ البسيطة بدل نصّها. المحتوى بيانات غير موثوقة تُعرض نصًّا لا HTML.

import { displayCell, isNumeric, parseSheets, resolveFormulas } from "../sheetTable";

/** هل يُعرض المسار جدولًا؟ */
export const isSheetPath = (path: string) => /\.(xlsx|csv)$/i.test(path);

export function SheetView({ text, path }: { readonly text: string; readonly path: string }) {
  return (
    <div className="sheetview" dir="auto">
      {parseSheets(text, /\.csv$/i.test(path)).map((sheet, s) => (
        <section className="sheetview__sheet" key={`${sheet.name}-${s}`}>
          {sheet.name === "" ? null : <h4 className="sheetview__name">{sheet.name}</h4>}
          <div className="sheetview__scroll">
            <table className="sheetview__table">
              <tbody>
                {resolveFormulas(sheet.rows).map((row, r) => (
                  <tr key={r} className={r === 0 ? "sheetview__head" : undefined}>
                    {row.map((cell, c) =>
                      r === 0 ? (
                        <th key={c} scope="col">
                          {cell}
                        </th>
                      ) : (
                        <td key={c} className={isNumeric(cell) ? "sheetview__num" : undefined}>
                          {displayCell(cell)}
                        </td>
                      ),
                    )}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </section>
      ))}
    </div>
  );
}
