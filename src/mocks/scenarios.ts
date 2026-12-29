import type { ProviderUsage, UsageSnapshot } from "../lib/types";
import { emptySnapshot } from "../lib/usage";
import { mockUsage } from "./usage";

/**
 * Browser-preview snapshots for account shapes this machine may not have.
 * Open the preview with `?mock=none`, `?mock=codex`, `?mock=error`, `?mock=offline`, `?mock=usefirst`, `?mock=sidepool`, or `?mock=leftover`.
 * Never used inside the app.
 */

function stub(
  source: ProviderUsage["source"],
  name: string,
  status: "not_set_up" | "error",
  note: string,
): ProviderUsage {
  return {
    id: source,
    name,
    symbol: "",
    plan: "Unavailable",
    accountType: "",
    source,
    limits: [],
    confidence: "unavailable",
    note,
    status,
  };
}

const codexPlus: ProviderUsage = {
  id: "codex",
  name: "Codex",
  symbol: "Cx",
  plan: "Plus",
  accountType: "Personal",
  source: "codex",
  confidence: "high",
  heroLabel: "Weekly limit",
  limits: [
    { label: "5-hour limit", usedPercent: 0, resetsIn: "5h 0m" },
    { label: "Weekly limit", usedPercent: 80, resetsIn: "3d 4h" },
  ],
  info: [{ label: "Limit resets", detail: "2 · expires in 5d 2h" }],
  status: "connected",
};

const notSetUp = {
  claude: stub(
    "claude",
    "Claude Code",
    "not_set_up",
    "Install Claude Code (then run claude auth login) or the Claude app, and sign in.",
  ),
  codex: stub("codex", "Codex", "not_set_up", "Install Codex, then run codex login."),
  cursor: stub("cursor", "Cursor", "not_set_up", "Install Cursor or the Cursor CLI, then sign in."),
  opencode: stub(
    "opencode",
    "OpenCode",
    "not_set_up",
    "Install OpenCode, then run opencode auth login and choose OpenCode Go.",
  ),
  agy: stub("agy", "Antigravity", "not_set_up", "Install Antigravity (agy), then run agy and sign in with Google."),
};

function withProviders(providers: ProviderUsage[]): UsageSnapshot {
  return { ...emptySnapshot(""), providers };
}

export function scenario(name: string | null): UsageSnapshot | null {
  switch (name) {
    case "core":
      // The common setup: Claude Code, Codex and Cursor (README screenshots).
      return {
        ...mockUsage,
        providers: mockUsage.providers.filter((p) => ["claude", "codex", "cursor"].includes(p.source)),
      };
    case "usefirst":
      // Room left on Codex and Antigravity: the All tab suggests the one that resets first.
      return {
        ...mockUsage,
        providers: mockUsage.providers.map((p) =>
          p.source === "codex" || p.source === "agy"
            ? { ...p, limits: p.limits.map((l) => ({ ...l, usedPercent: Math.round(l.usedPercent / 4) })) }
            : p,
        ),
      };
    case "sidepool":
      // Issues #32/#34: Grok Bot weekly and Gemini weekly spent, Codex nearly free.
      // Cursor stays usable with a caveat; Antigravity comes back next.
      return {
        ...mockUsage,
        providers: mockUsage.providers
          .filter((p) => ["codex", "cursor", "agy"].includes(p.source))
          .map((p) => {
            if (p.source === "codex") return { ...p, limits: p.limits.map((l) => ({ ...l, usedPercent: 2 })) };
            if (p.source === "agy") return { ...p, limits: p.limits.map((l) => ({ ...l, usedPercent: 100 })) };
            return {
              ...p,
              limits: p.limits.map((l) =>
                l.label === "Grok Bot weekly" ? { ...l, usedPercent: 100 } : { ...l, usedPercent: 2 },
              ),
            };
          }),
      };
    case "none":
      return withProviders(Object.values(notSetUp));
    case "codex":
      return withProviders([notSetUp.claude, codexPlus, notSetUp.cursor, notSetUp.opencode, notSetUp.agy]);
    case "leftover":
      // Issue #185: Claude Code left a folder behind, but no sign-in and no tokens (`sampleHistory` leaves them out).
      return withProviders([notSetUp.claude, codexPlus, notSetUp.cursor, notSetUp.opencode, notSetUp.agy]);
    case "error":
      return {
        ...mockUsage,
        providers: [
          ...mockUsage.providers.filter((p) => p.source === "claude"),
          stub("codex", "Codex", "error", "Codex sign-in expired. Open Codex once to refresh it."),
          notSetUp.cursor,
          notSetUp.opencode,
          stub("agy", "Antigravity", "error", "agy /usage failed. Run agy once and sign in with Google."),
        ],
      };
    case "offline":
      // issue 145: woken from hibernation before the network is back. Cursor keeps its figures from
      // 15 hours ago and says there is no connection (no report link); the panel reads again soon.
      return {
        ...mockUsage,
        providers: mockUsage.providers.map((p) =>
          p.source === "cursor"
            ? {
                ...p,
                status: "error" as const,
                offline: true,
                note: "No connection to Cursor: api2.cursor.sh could not be reached.",
                fetchedAt: Math.floor(Date.now() / 1000) - 15 * 3600,
              }
            : p,
        ),
      };
    default:
      return null;
  }
}
