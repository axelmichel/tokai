import { createResource, createSignal, For, Show } from "solid-js";
import InfoTip from "../../components/InfoTip";
import { ModelMark } from "../../components/icons";
import ReportLink from "../../components/ReportLink";
import { accountOf, claudeView, withAccount } from "../../lib/accounts";
import { consoleKeyHint } from "../../lib/consoleKey";
import { SOURCE_ORDER } from "../../lib/history";
import { english, labelText, placeText, readText, t, tAround, whyText } from "../../lib/i18n";
import { TOOL_NAMES } from "../../lib/sessions";
import { connectSteps, type ProviderSource } from "../../lib/setupSteps";
import type { ProviderUsage, UsageHistory, UsageSnapshot } from "../../lib/types";
import { sourceStatus } from "../../lib/usageRows";
import SignInCommand from "./SignInCommand";

type Os = "mac" | "windows" | "linux";

function detectOs(): Os {
  const ua = navigator.userAgent;
  if (/Mac/i.test(ua)) return "mac";
  if (/Win/i.test(ua)) return "windows";
  return "linux";
}

const NAMES: Record<ProviderSource, string> = TOOL_NAMES;

const FOLDERS: Record<"home" | "projects" | "sessions" | "opencode" | "agy", Record<Os, string>> = {
  home: { linux: "~", windows: "%USERPROFILE%", mac: "~" },
  projects: { linux: "/.claude/projects", windows: "\\.claude\\projects", mac: "/.claude/projects" },
  sessions: { linux: "/.codex/sessions", windows: "\\.codex\\sessions", mac: "/.codex/sessions" },
  opencode: {
    linux: "/.local/share/opencode/",
    windows: "\\.local\\share\\opencode\\",
    mac: "/.local/share/opencode/",
  },
  agy: {
    linux: "/.gemini/antigravity-cli/conversations",
    windows: "\\.gemini\\antigravity-cli\\conversations",
    mac: "/.gemini/antigravity-cli/conversations",
  },
};
const folder = (name: keyof typeof FOLDERS, os: Os) => FOLDERS.home[os] + FOLDERS[name][os];

/** Where the Cursor CLI keeps its sign-in. */
const CURSOR_CLI: Record<Os, string> = { linux: "~/.config/cursor", windows: "%APPDATA%\\Cursor", mac: "Keychain" };

/** Where each tool's sign-in is read from, per OS. Mirrors docs/platforms.md. */
function signInPlace(source: ProviderSource, os: Os): string {
  switch (source) {
    case "claude":
    case "codex":
      return t(`signIn.${source}.${os}`);
    case "cursor":
      return t("signIn.cursor", { place: CURSOR_CLI[os] });
    case "opencode":
      return t("signIn.opencode", { path: `${folder("opencode", os)}auth.json` });
    case "agy":
      return t("signIn.agy");
  }
}

/** Where each tool's token history is read from, per OS. */
function historyPlace(source: ProviderSource, os: Os): string {
  switch (source) {
    case "claude":
      return t("historyFrom.claude", { path: folder("projects", os) });
    case "codex":
      return t("historyFrom.codex", { path: folder("sessions", os) });
    case "cursor":
      return t("historyFrom.cursor");
    case "opencode":
      return t("historyFrom.opencode", { path: `${folder("opencode", os)}opencode.db` });
    case "agy":
      return t("historyFrom.agy", { path: folder("agy", os) });
  }
}

/** Where an entry's history and sign-in are read. A second Claude account reads its own folder (`claudeAccounts[].folder`). */
function placesOf(snapshot: UsageSnapshot, id: ProviderSource, os: Os, entry: ProviderUsage | undefined) {
  const key = entry ? accountOf(entry) : "";
  if (!entry || !key) return { history: historyPlace(id, os), signIn: signInPlace(id, os) };
  const folder = claudeView(snapshot, entry).folder;
  return {
    history: t("accounts.transcripts", { folder }),
    signIn: os === "mac" ? t("accounts.keychainItem", { key }) : `${folder}/.credentials.json`,
  };
}

function ago(unixSecs: number | null | undefined): string {
  if (!unixSecs) return t("ago.notYet");
  const secs = Math.max(0, Math.floor(Date.now() / 1000 - unixSecs));
  if (secs < 60) return t("ago.justNow");
  const [size, unit] = secs < 3600 ? [60, "min"] : secs < 86_400 ? [3600, "h"] : [86_400, "d"];
  return t("ago.time", { time: `${Math.floor(secs / Number(size))} ${unit}` });
}

type Field = "account" | "limits" | "history" | "signIn" | "looked" | "quality";

/** A field's name with the "i" that explains it. */
function FieldName(props: { field: Field }) {
  const name = () => t(`sources.${props.field}`);
  return (
    <>
      {name()} <InfoTip text={t(`sources.tip.${props.field}`)} label={t("sources.about", { field: name() })} />
    </>
  );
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
      return planLabel === type ? labelText(type) : `${labelText(type)} · ${planLabel}`;
    }
    return provider?.accountType ? `${labelText(provider.accountType)} · ${provider.plan}` : "–";
  };

  // Where the sign-in was looked for, and a report link when that did not help.
  const Looked = (p: { id: ProviderSource }) => {
    const checks = () => props.snapshot.checks?.[p.id] ?? [];
    const provider = () => props.snapshot.providers.find((x) => x.source === p.id);
    const status = () => sourceStatus(props.snapshot, p.id);
    return (
      <div class="source-card__looked">
        <Show when={checks().length > 0}>
          <span class="source-card__looked-head">
            <FieldName field="looked" />
          </span>
          <ul>
            <For each={checks()}>
              {(check) => (
                <li class={`is-${check.state}`}>
                  {placeText(check.place)}: {t(`found.${check.state}`)}
                </li>
              )}
            </For>
          </ul>
        </Show>
        <p class="source-card__sub">
          {t("sources.stillMissing")}{" "}
          <ReportLink
            snapshot={props.snapshot}
            tool={{ source: p.id, name: NAMES[p.id], note: provider()?.note }}
            status={english(`status.label.${status()}`)}
          />
        </p>
      </div>
    );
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
          <h1 class="analytics__title">{t("nav.sources")}</h1>
          <p class="analytics__subtitle">{t("sources.subtitle")}</p>
        </div>
        <button class="analytics__back" type="button" disabled={checking()} onClick={() => void checkAgain()}>
          {t(checking() ? "status.label.checking" : "sources.checkAgain")}
        </button>
      </div>
      <Show when={os === "mac"}>
        <p class="sources-pane__note">
          {tAround("sources.macNote", "button")[0]}
          <strong>{t("sources.macButton")}</strong>
          {tAround("sources.macNote", "button")[1]}
        </p>
      </Show>
      <Show when={props.snapshot.account.pockets.includes("api") && consoleKey() === null}>
        <p class="sources-pane__note">
          {tAround("sources.consoleNote", "place")[0]}
          <strong>{t("sources.consolePlace")}</strong>
          {tAround("sources.consoleNote", "place")[1]}
        </p>
      </Show>

      <For each={entries()}>
        {({ id, provider: entry }) => {
          const provider = () => entry ?? props.snapshot.providers.find((p) => p.source === id);
          const status = () => (entry ? (entry.status ?? "connected") : sourceStatus(props.snapshot, id));
          const hist = () => props.history?.sources.find((s) => s.source === id);
          const places = () => placesOf(props.snapshot, id, os, entry);
          return (
            <section class="card source-card">
              <div class="limits__head">
                <ModelMark source={id} />
                <span class="limits__name">{withAccount(NAMES[id], entry)}</span>
                <span class={`source-card__status is-${status()}`}>
                  {t(`status.label.${status()}`)}
                  <InfoTip
                    text={t(`status.tip.${status()}`)}
                    label={t("sources.about", { field: t(`status.label.${status()}`) })}
                  />
                </span>
              </div>

              <Show
                when={status() !== "not_set_up"}
                fallback={
                  <div class="source-card__connect">
                    <p>{t("sources.toConnect", { tool: NAMES[id] })}</p>
                    <ol>
                      <For each={connectSteps(id)}>{(step) => <li>{step}</li>}</For>
                    </ol>
                    <SignInCommand source={id} />
                    {/* Only when it says more than the steps: which step is missing. */}
                    <Show when={provider()?.note?.includes("installed but")}>
                      <p class="source-card__reason">{whyText(provider()!.note ?? "")}</p>
                    </Show>
                    <Looked id={id} />
                  </div>
                }
              >
                <Show when={status() === "error"}>
                  <p class="source-card__reason is-error">{whyText(provider()?.note ?? "")}</p>
                  <Looked id={id} />
                </Show>
                <dl class="source-card__facts">
                  <dt>
                    <FieldName field="account" />
                  </dt>
                  <dd>{planText(id, provider())}</dd>

                  <dt>
                    <FieldName field="limits" />
                  </dt>
                  <dd>
                    {t(`limitsFrom.${id}`)}
                    <span class="source-card__sub">
                      {t("sources.lastRead", { age: ago(provider()?.fetchedAt) })}
                      {/* A fallback reading explains itself; an error already shows its reason above. */}
                      <Show when={status() === "connected" && provider()?.confidence !== "high" && provider()?.note}>
                        {" · "}
                        {whyText(provider()!.note ?? "")}
                      </Show>
                    </span>
                  </dd>

                  <dt>
                    <FieldName field="history" />
                  </dt>
                  <dd>
                    {places().history}
                    <span class="source-card__sub">{hist() ? readText(hist()!.note) : t("sources.whenOpened")}</span>
                  </dd>

                  <dt>
                    <FieldName field="signIn" />
                  </dt>
                  <dd>
                    <code>{places().signIn}</code>
                    <span class="source-card__sub">{t("sources.readOnly")}</span>
                  </dd>

                  <dt>
                    <FieldName field="quality" />
                  </dt>
                  <dd class="source-card__quality">{provider() ? t(`confidence.${provider()!.confidence}`) : "–"}</dd>
                </dl>
              </Show>
            </section>
          );
        }}
      </For>
    </div>
  );
}
