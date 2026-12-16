// قائمة أوامر الشرطة المائلة فوق المُنشئ، ولوحة نتيجتها أو تأكيدها تحته. عرض فقط: الحالة في `useSlashCommands`.

import { useTranslator } from "../../app/context";
import type { SlashController } from "../../p08/slash/useSlashCommands";

export const SLASH_MENU_ID = "composer-slash-menu";

export function slashOptionId(index: number): string {
  return `${SLASH_MENU_ID}-${index}`;
}

export function SlashMenu({ slash }: { readonly slash: SlashController }) {
  const translator = useTranslator();
  if (!slash.open) return null;
  return (
    <ul id={SLASH_MENU_ID} className="slash-menu" role="listbox" aria-label={translator.t("ui.slash.menu")}>
      {slash.items.map((item, index) => {
        const { command } = item;
        const argument = command.argumentKey === undefined ? "" : ` [${translator.t(command.argumentKey)}]`;
        return (
          <li
            key={command.name}
            id={slashOptionId(index)}
            role="option"
            aria-selected={index === slash.active}
            aria-disabled={item.unavailableKey !== null}
            className={`slash-menu__item${index === slash.active ? " is-active" : ""}${item.unavailableKey === null ? "" : " is-unavailable"}`}
            onMouseEnter={() => slash.setActive(index)}
            onMouseDown={(event) => {
              // يُبقي التركيز في المربع.
              event.preventDefault();
              slash.pick(command);
            }}
          >
            <span className="slash-menu__name" dir="ltr">{`/${command.name}${argument}`}</span>
            <span className="slash-menu__summary">{translator.t(item.unavailableKey ?? command.summaryKey)}</span>
          </li>
        );
      })}
    </ul>
  );
}

export function SlashPanel({ slash }: { readonly slash: SlashController }) {
  const translator = useTranslator();
  const panel = slash.panel;
  if (panel.kind === "IDLE") return null;
  if (panel.kind === "RUNNING") {
    return (
      <div className="slash-panel" role="status" aria-busy="true">
        <p className="slash-panel__title" dir="ltr">{`/${panel.name}`}</p>
        <p>{translator.t("ui.slash.running")}</p>
      </div>
    );
  }
  if (panel.kind === "CONFIRM") {
    return (
      <div className="slash-panel slash-panel--confirm" role="alertdialog" aria-label={translator.t("ui.slash.confirm_title")}>
        <p className="slash-panel__title" dir="ltr">{`/${panel.command.name}`}</p>
        <p>{translator.t(panel.command.confirmKey ?? "ui.slash.confirm_title")}</p>
        <div className="slash-panel__actions">
          <button type="button" className="button" onClick={slash.confirm}>
            {translator.t("ui.slash.confirm_yes")}
          </button>
          <button type="button" className="button button--secondary" onClick={slash.dismiss}>
            {translator.t("ui.slash.confirm_no")}
          </button>
        </div>
      </div>
    );
  }
  const { output } = panel;
  return (
    <div className={`slash-panel slash-panel--${output.tone}`} role={output.tone === "error" ? "alert" : "status"}>
      <div className="slash-panel__head">
        <p className="slash-panel__title">{output.title}</p>
        <button type="button" className="icon-button slash-panel__close" aria-label={translator.t("ui.slash.close")} title={translator.t("ui.slash.close")} onClick={slash.dismiss}>
          {"×"}
        </button>
      </div>
      {output.rows === undefined || output.rows.length === 0 ? null : (
        <table className="slash-panel__rows">
          <tbody>
            {output.rows.map(([name, value], index) => (
              <tr key={`${name}-${index}`}>
                <th scope="row" dir="auto">{name}</th>
                <td dir="auto">{value}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {output.lines.map((line, index) => (
        <p key={index} dir="auto" className="slash-panel__line">
          {line}
        </p>
      ))}
    </div>
  );
}
