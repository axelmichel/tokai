import { t } from "../lib/i18n";
import { osName, reportUrl } from "../lib/reportIssue";
import type { UsageSnapshot } from "../lib/types";
import { openPage } from "../lib/updates";
import "../styles/report.css";

/**
 * "Report this problem": a prefilled GitHub issue for a tool Tokai cannot
 * read (its message, where it looked, Tokai's version and the system, home
 * folders removed). Opens in the browser for the user to read and submit.
 */
/** The tool being reported: a panel card, or a Sources row. */
export type ReportedTool = {
  source: keyof NonNullable<UsageSnapshot["checks"]>;
  name: string;
  note?: string | null;
  /** The note as the tool gave it, when `note` is translated: the issue stays in English. */
  reason?: string;
};

export default function ReportLink(props: { snapshot: UsageSnapshot; tool: ReportedTool; status: string }) {
  const open = (event: MouseEvent) => {
    event.stopPropagation();
    openPage(
      reportUrl({
        tool: props.tool.name,
        status: props.status,
        note: props.tool.reason ?? props.tool.note ?? undefined,
        checks: props.snapshot.checks?.[props.tool.source],
        version: __APP_VERSION__,
        os: osName(navigator.userAgent),
      }),
    );
  };
  return (
    <button type="button" class="report-link" onClick={open}>
      {t("report.link")}
    </button>
  );
}
