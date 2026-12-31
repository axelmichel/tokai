import { t } from "../../lib/i18n";
import type { Confidence } from "../../lib/types";

/** The Analytics tab's last line: how sure the figures are, and where they come from. */
export default function AnalyticsFooter(props: { confidence: Confidence }) {
  return (
    <footer class="analytics__footer">
      <span class="confidence-pill">
        <span class="confidence-pill__icon" aria-hidden="true">
          {props.confidence === "high" ? "✓" : "!"}
        </span>
        {t("analytics.confidence", { level: t(`confidence.${props.confidence}`) })}
      </span>
      <span>{t("analytics.footer")}</span>
    </footer>
  );
}
