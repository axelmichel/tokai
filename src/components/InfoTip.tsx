import { t } from "../lib/i18n";

let nextId = 0;

/**
 * A small "i" that explains a field. Shows on hover and on keyboard focus;
 * screen readers get the text through aria-describedby.
 */
export default function InfoTip(props: { text: string; label?: string }) {
  const id = `info-tip-${++nextId}`;
  return (
    <span class="info-tip">
      <button
        type="button"
        class="info-tip__btn"
        aria-label={props.label ?? t("sources.whatIsThis")}
        aria-describedby={id}
      >
        i
      </button>
      <span role="tooltip" id={id} class="info-tip__bubble">
        {props.text}
      </span>
    </span>
  );
}
