import { openDashboard } from "../lib/dashboards";
import { t } from "../lib/i18n";
import type { SourceId } from "../lib/types";
import "../styles/dashboard-link.css";
import { GlobeIcon } from "./icons";

/** A small globe that opens the tool's own usage page in the browser (issue 153): the panel's cards and tabs, Limits. */
export default function DashboardLink(props: { source: Exclude<SourceId, "all"> }) {
  const label = () => t(`dashboard.${props.source}`);
  return (
    <button
      type="button"
      class="dashboard-link"
      title={label()}
      aria-label={label()}
      onClick={() => openDashboard(props.source)}
    >
      <GlobeIcon />
    </button>
  );
}
