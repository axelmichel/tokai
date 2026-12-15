import { freshTokens, SOURCE_ORDER } from "./history";
import type { HourBucket, SourceId, UsageSnapshot } from "./types";
import { sourceStatus } from "./usageRows";

type ProviderSource = Exclude<SourceId, "all">;

/**
 * The tools the user has, in the usual order: set up (working, failing or still
 * being checked), or with measured tokens in `buckets`. A tool that is not set up
 * and left no tokens stays out of legends and lists; one that left tokens keeps
 * them, named, so a column is never drawn in a color the legend does not explain.
 */
export function presentSources(
  snapshot: Pick<UsageSnapshot, "providers" | "pending">,
  buckets: HourBucket[],
): ProviderSource[] {
  const measured = new Set(buckets.filter((b) => freshTokens(b) > 0).map((b) => b.source));
  return SOURCE_ORDER.filter((s) => measured.has(s) || sourceStatus(snapshot, s) !== "not_set_up");
}
