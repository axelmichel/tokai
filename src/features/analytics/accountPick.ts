import { createSignal } from "solid-js";
import { accountOf } from "../../lib/accounts";
import type { ProviderUsage, SourceId } from "../../lib/types";

/**
 * The sidebar's pick: a tool, or one Claude account under Claude Code (its
 * folder key). `matches` keeps the tokens, sessions and entries of the pick.
 */
export function createSourcePick() {
  const [source, setSource] = createSignal<SourceId>("all");
  const [account, setAccount] = createSignal<string | null>(null);
  return {
    source,
    /** A Claude account's folder key, or null for every account. */
    account,
    pick(id: SourceId, key: string | null = null) {
      setSource(id);
      setAccount(key);
    },
    matches: (row: { account?: string }) => account() === null || (row.account ?? "") === account(),
    /** A set-up entry of the pick. */
    shows: (p: ProviderUsage) =>
      (source() === "all" || p.source === source()) &&
      (account() === null || accountOf(p) === account()) &&
      p.status !== "not_set_up",
  };
}
