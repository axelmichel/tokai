import { createResource, createSignal, For, Show } from "solid-js";
import InfoTip from "../../components/InfoTip";
import { ModelMark } from "../../components/icons";
import { accountOf, claudeView, withAccount } from "../../lib/accounts";
import { consoleKeyHint } from "../../lib/consoleKey";
import { SOURCE_ORDER } from "../../lib/history";
import type { ProviderUsage, SourceId, UsageHistory, UsageSnapshot } from "../../lib/types";
import { sourceStatus } from "../../lib/usageRows";

type ProviderSource = Exclude<SourceId, "all">;
type Os = "mac" | "windows" | "linux";

function detectOs(): Os {
  const ua = navigator.userAgent;
  if (/Mac/i.test(ua)) return "mac";
  if (/Win/i.test(ua)) return "windows";
  return "linux";
}

const NAMES: Record<ProviderSource, string> = {
  claude: "Claude Code",
  codex: "Codex",
  cursor: "Cursor",
  opencode: "OpenCode",
  agy: "Antigravity",
};

/** What each tool is read from, per OS. Mirrors docs/platforms.md. */
const SIGN_IN: Record<ProviderSource, Record<Os, string>> = {
  claude: {
    linux: "~/.claude/.credentials.json",
    windows: "%USERPROFILE%\\.claude\\.credentials.json",
    mac: "Keychain item “Claude Code-credentials”",
  },
  codex: {
    linux: "~/.codex/auth.json (or the system keyring)",
    windows: "%USERPROFILE%\\.codex\\auth.json (or Credential Manager)",
    mac: "~/.codex/auth.json (or the Keychain)",
  },
  cursor: {
    linux: "~/.config/Cursor/User/globalStorage/state.vscdb",
    windows: "%APPDATA%\\Cursor\\User\\globalStorage\\state.vscdb",
    mac: "~/Library/Application Support/Cursor/User/globalStorage/state.vscdb",
  },
  opencode: {
    linux: "~/.local/share/opencode/auth.json (the opencode-go key)",
    windows: "%USERPROFILE%\\.local\\share\\opencode\\auth.json (the opencode-go key)",
    mac: "~/.local/share/opencode/auth.json (the opencode-go key)",
  },
  agy: {
    linux: "agy's own sign-in, used by agy itself (Tokai never sees it)",
    windows: "agy's own sign-in, used by agy itself (Tokai never sees it)",
    mac: "agy's own sign-in, used by agy itself (Tokai never sees it)",
  },
};

const HISTORY_FROM: Record<ProviderSource, Record<Os, string>> = {
  claude: {
    linux: "Session transcripts in ~/.claude/projects",
    windows: "Session transcripts in %USERPROFILE%\\.claude\\projects",
    mac: "Session transcripts in ~/.claude/projects",
  },
  codex: {
    linux: "Session logs in ~/.codex/sessions",
    windows: "Session logs in %USERPROFILE%\\.codex\\sessions",
    mac: "Session logs in ~/.codex/sessions",
  },
  cursor: {
    linux: "Your account's usage events on cursor.com",
    windows: "Your account's usage events on cursor.com",
    mac: "Your account's usage events on cursor.com",
  },
  opencode: {
    linux: "Messages in ~/.local/share/opencode/opencode.db",
    windows: "Messages in %USERPROFILE%\\.local\\share\\opencode\\opencode.db",
    mac: "Messages in ~/.local/share/opencode/opencode.db",
  },
  agy: {
    linux: "Conversations in ~/.gemini/antigravity-cli/conversations",
    windows: "Conversations in %USERPROFILE%\\.gemini\\antigravity-cli\\conversations",
    mac: "Conversations in ~/.gemini/antigravity-cli/conversations",
  },
};

const LIMITS_FROM: Record<ProviderSource, string> = {
  claude: "Anthropic's usage service, the numbers Claude Code's /usage shows",
  codex: "ChatGPT's usage service, the numbers Codex's /status shows",
  cursor: "Cursor's dashboard service, the numbers cursor.com/dashboard shows",
  opencode: "OpenCode Go's usage service, the 5-hour, weekly and monthly meters of your OpenCode Go plan",
  agy: "agy's own /usage, the weekly limits of your Google AI plan (asked at most every 5 minutes, no model call)",
};

const CONNECT_STEPS: Record<ProviderSource, string[]> = {
  claude: [
    "Install Claude Code.",
    "Run claude in a terminal and sign in (/login).",
    "Tokai picks it up on the next refresh.",
  ],
  codex: ["Install Codex.", "Run codex login and sign in with ChatGPT.", "Tokai picks it up on the next refresh."],
  cursor: ["Install Cursor.", "Open Cursor and sign in to your account.", "Tokai picks it up on the next refresh."],
  opencode: [
    "Install OpenCode.",
    "Run opencode auth login and choose OpenCode Go.",
    "Tokai picks it up on the next refresh.",
  ],
  agy: ["Install Antigravity (agy).", "Run agy and sign in with Google.", "Tokai picks it up on the next refresh."],
};

const TIPS = {
  account: "The account type and plan Tokai found for this sign-in.",
  limits:
    "Live limits come from the tool's own usage service: the same numbers the tool shows you. Last read is when Tokai last asked.",
  history:
    "Analytics counts tokens from the tool's own records. Logs on this computer are read in place; nothing is uploaded.",
  signIn:
    "Where Tokai found the sign-in. Tokai only reads it: it never changes, refreshes or deletes it, so it can never sign the tool out.",
  quality:
    "High: read live just now. Medium: from a recent saved copy. Low: from an older snapshot. Unavailable: nothing could be read.",
};

const STATUS: Record<string, { label: string; tip: string }> = {
  connected: { label: "Connected", tip: "Signed in on this computer and readable." },
  not_set_up: {
    label: "Not connected",
    tip: "Not installed or not signed in on this computer. Follow the steps below.",
  },
  error: { label: "Needs attention", tip: "Set up, but the last read failed. The reason is below." },
  checking: { label: "Checking…", tip: "Tokai is reading this tool now." },
};

function ago(unixSecs: number | null | undefined): string {
  if (!unixSecs) return "not yet";
  const secs = Math.max(0, Math.floor(Date.now() / 1000 - unixSecs));
  if (secs < 60) return "just now";
  if (secs < 3600) return `${Math.floor(secs / 60)} min ago`;
  if (secs < 86_400) return `${Math.floor(secs / 3600)} h ago`;
  return `${Math.floor(secs / 86_400)} d ago`;
}

export default function SourcesPane(props: {
  snapshot: UsageSnapshot;
  history: UsageHistory | null;
  onCheckAgain: () => Promise<void>;
}) {
  const os = detectOs();
  const [consoleKey] = createResource(consoleKeyHint);
  const [checking, setChecking] = createSignal(false);

  async function checkAgain() {
    setChecking(true);
    try {
      await props.onCheckAgain();
    } finally {
      setChecking(false);
    }
  }

  // Claude describes its seat on the account, not the provider row.
  const planText = (id: ProviderSource, provider: ProviderUsage | undefined) => {
    if (id === "claude") {
      const { mode, planLabel } = claudeView(props.snapshot, provider).account;
      if (mode === "unknown" || !planLabel) return "–";
      const type = mode === "api" ? "API" : mode[0].toUpperCase() + mode.slice(1);
      return planLabel === type ? type : `${type} · ${planLabel}`;
    }
    return provider?.accountType ? `${provider.accountType} · ${provider.plan}` : "–";
  };

  /** One card per tool; with several Claude accounts, one per account. */
  type Entry = { id: ProviderSource; provider: ProviderUsage | undefined };
  const entries = (): Entry[] =>
    SOURCE_ORDER.flatMap((id): Entry[] => {
      const list = props.snapshot.providers.filter((p) => p.source === id);
      return list.length > 1 ? list.map((provider) => ({ id, provider })) : [{ id, provider: undefined }];
    });

  return (
    <div class="sources-pane">
      <div class="sources-pane__head">
        <div>
          <h1 class="analytics__title">Sources</h1>
          <p class="analytics__subtitle">
            Tokai connects on its own. It reads the sign-in each tool already saved on this computer and asks that
            tool's usage service. There is nothing to click: sign in to a tool and it shows up here.
          </p>
        </div>
        <button class="analytics__back" type="button" disabled={checking()} onClick={() => void checkAgain()}>
          {checking() ? "Checking…" : "Check again"}
        </button>
      </div>
      <Show when={os === "mac"}>
        <p class="sources-pane__note">
          On macOS, the first read of Claude Code's sign-in asks to let Tokai use its Keychain item. Choose{" "}
          <strong>Always Allow</strong> so it does not ask again.
        </p>
      </Show>
      <Show when={props.snapshot.account.pockets.includes("api") && consoleKey() === null}>
        <p class="sources-pane__note">
          Claude Console spend is not read yet. To fill the Claude card's API row, paste an Admin API key from your
          Console organization under <strong>Settings → Claude Console spend</strong>.
        </p>
      </Show>

      <For each={entries()}>
        {({ id, provider: entry }) => {
          const provider = () => entry ?? props.snapshot.providers.find((p) => p.source === id);
          const status = () => (entry ? (entry.status ?? "connected") : sourceStatus(props.snapshot, id));
          const hist = () => props.history?.sources.find((s) => s.source === id);
          // A second Claude account reads its own folder (`claudeAccounts[].folder`).
          const folder = () => (entry && accountOf(entry) ? claudeView(props.snapshot, entry).folder : null);
          return (
            <section class="card source-card">
              <div class="limits__head">
                <ModelMark source={id} />
                <span class="limits__name">{withAccount(NAMES[id], entry)}</span>
                <span class={`source-card__status is-${status()}`}>
                  {STATUS[status()].label}
                  <InfoTip text={STATUS[status()].tip} label={`About ${STATUS[status()].label}`} />
                </span>
              </div>

              <Show
                when={status() !== "not_set_up"}
                fallback={
                  <div class="source-card__connect">
                    <p>To connect {NAMES[id]}:</p>
                    <ol>
                      <For each={CONNECT_STEPS[id]}>{(step) => <li>{step}</li>}</For>
                    </ol>
                    {/* Only when it says more than the steps: which step is missing. */}
                    <Show when={provider()?.note?.includes("installed but")}>
                      <p class="source-card__reason">{provider()!.note}</p>
                    </Show>
                  </div>
                }
              >
                <Show when={status() === "error"}>
                  <p class="source-card__reason is-error">{provider()?.note}</p>
                </Show>
                <dl class="source-card__facts">
                  <dt>
                    Account <InfoTip text={TIPS.account} label="About Account" />
                  </dt>
                  <dd>{planText(id, provider())}</dd>

                  <dt>
                    Usage limits <InfoTip text={TIPS.limits} label="About Usage limits" />
                  </dt>
                  <dd>
                    {LIMITS_FROM[id]}
                    <span class="source-card__sub">
                      Last read {ago(provider()?.fetchedAt)}
                      {/* A fallback reading explains itself; an error already shows its reason above. */}
                      <Show when={status() === "connected" && provider()?.confidence !== "high" && provider()?.note}>
                        {" · "}
                        {provider()!.note}
                      </Show>
                    </span>
                  </dd>

                  <dt>
                    Token history <InfoTip text={TIPS.history} label="About Token history" />
                  </dt>
                  <dd>
                    {folder() ? `Session transcripts in ${folder()}/projects` : HISTORY_FROM[id][os]}
                    <span class="source-card__sub">{hist() ? hist()!.note : "Read when Analytics opens"}</span>
                  </dd>

                  <dt>
                    Sign-in <InfoTip text={TIPS.signIn} label="About Sign-in" />
                  </dt>
                  <dd>
                    <code>
                      {folder()
                        ? os === "mac"
                          ? `Keychain item “Claude Code-credentials-${accountOf(entry!)}”`
                          : `${folder()}/.credentials.json`
                        : SIGN_IN[id][os]}
                    </code>
                    <span class="source-card__sub">Read-only</span>
                  </dd>

                  <dt>
                    Data quality <InfoTip text={TIPS.quality} label="About Data quality" />
                  </dt>
                  <dd class="source-card__quality">{provider()?.confidence ?? "–"}</dd>
                </dl>
              </Show>
            </section>
          );
        }}
      </For>
    </div>
  );
}
