import { createMemo, createResource, For, Match, onCleanup, onMount, Show, Switch } from "solid-js";
import { t, toldText } from "../../lib/i18n";
import { decimal, language } from "../../lib/language";
import { plain, releasesBetween } from "../../lib/releaseNotes";
import { openWhatsNew } from "../../lib/takeover";
import {
  checkForUpdate,
  githubReleaseUrl,
  installKind,
  installUpdate,
  openPage,
  releaseList,
  updateBusy,
  updateState,
  waitingUpdate,
} from "../../lib/updates";
import { dragFromBar } from "../../lib/windowMode";
import { Branded, type BrandedText } from "../whatsnew/Branded";
import { Aurora, Burst, Odometer } from "../whatsnew/fx";
import { ArrowOut, CloseIcon } from "../whatsnew/Slides";
import "../../styles/whats-new.css";
import "../../styles/updates.css";

const MB = 1_000_000;
const SHOWN = 4;
/**
 * The update card: what is waiting, what it brings (the features named in
 * its notes), and one button. The ring fills as it downloads, spins while it
 * installs, and bursts as Tokai restarts.
 */
export default function UpdateCard(props: { onClose: () => void }) {
  const [kind] = createResource(installKind);
  const update = waitingUpdate;
  const [list] = createResource(
    () => update()?.version,
    (version) => releaseList(version).catch(() => []),
  );
  /** Feature titles from every release between this one and the new one. */
  const coming = createMemo(() => {
    const u = update();
    if (!u || !list()) return [];
    return releasesBetween(list() ?? [], u.current, u.version, 10, language()).flatMap(({ notes }) =>
      (notes?.sections ?? [])
        .filter((s) => s.kind === "features")
        .flatMap((s) => s.items)
        .map((item) => plain(item.title ?? item.body).replace(/\.$/, "")),
    );
  });
  const percent = () => {
    const s = updateState();
    if (s.phase === "downloading") return s.total ? Math.min(100, (s.downloaded / s.total) * 100) : 4;
    if (s.phase === "installing" || s.phase === "restarting") return 100;
    return 0;
  };
  const spinning = () => ["checking", "installing"].includes(updateState().phase);

  onMount(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && !updateBusy() && props.onClose();
    window.addEventListener("keydown", onKey);
    onCleanup(() => window.removeEventListener("keydown", onKey));
  });

  return (
    <div class={`wn is-live up up--${updateState().phase}`}>
      <Aurora />
      {/* biome-ignore lint/a11y/noStaticElementInteractions: drags the window by its top bar, as the panel's header does; nothing to do from the keyboard */}
      <header class="wn-top" onMouseDown={dragFromBar}>
        <span class="wn-top__brand">
          <span class="wn-wordmark">tokai</span> · {t("update.brand")}
        </span>
        <Show when={!updateBusy()}>
          <button
            type="button"
            class="wn-close"
            aria-label={t("update.close")}
            title={t("update.closeHint")}
            onClick={props.onClose}
          >
            <CloseIcon />
          </button>
        </Show>
      </header>

      <div class="up-orb">
        <svg class={`up-orb__ring${spinning() ? " is-spinning" : ""}`} viewBox="0 0 200 200" aria-hidden="true">
          <defs>
            <linearGradient id="up-ring" x1="0" y1="0" x2="1" y2="1">
              <stop offset="0%" style={{ "stop-color": "var(--series-cursor)" }} />
              <stop offset="50%" style={{ "stop-color": "var(--series-agy)" }} />
              <stop offset="100%" style={{ "stop-color": "var(--series-claude)" }} />
            </linearGradient>
          </defs>
          <g class="up-orb__sats">
            <circle cx="100" cy="8" r="3" />
            <circle cx="192" cy="100" r="2.2" />
            <circle cx="35" cy="165" r="2.6" />
          </g>
          <circle class="up-orb__track" cx="100" cy="100" r="78" />
          <circle
            class="up-orb__fill"
            cx="100"
            cy="100"
            r="78"
            pathLength="100"
            transform="rotate(-90 100 100)"
            style={{
              "stroke-dasharray": `${spinning() ? 22 : percent()} 100`,
              // A round cap would draw a dot at 0%.
              opacity: spinning() || percent() > 0 ? 1 : 0,
            }}
          />
        </svg>
        <Show when={updateState().phase === "restarting"}>
          <Burst count={44} spread={150} />
        </Show>
        <div class="up-orb__center" aria-live="polite">
          <Switch>
            <Match when={updateState().phase === "checking"}>
              <span class="up-orb__kicker">{t("update.checking")}</span>
              <span class="up-dots" aria-hidden="true">
                <i />
                <i />
                <i />
              </span>
            </Match>
            <Match when={updateState().phase === "current"}>
              <svg class="up-check" viewBox="0 0 48 48" width="46" height="46" aria-hidden="true">
                <path d="M13 25 21 33 36 16" pathLength="1" />
              </svg>
              <span class="up-orb__kicker">{t("update.upToDate")}</span>
            </Match>
            <Match when={updateState().phase === "failed" && !update()}>
              <span class="up-orb__big up-orb__big--warn">!</span>
            </Match>
            <Match when={updateState().phase === "downloading"}>
              <span class="up-orb__big">{Math.round(percent())}%</span>
              <span class="up-orb__kicker">{downloaded()}</span>
            </Match>
            <Match when={updateState().phase === "installing"}>
              <span class="up-orb__kicker">{t("update.installing")}</span>
              <span class="up-orb__version">{update()?.version}</span>
            </Match>
            <Match when={updateState().phase === "restarting"}>
              <span class="up-orb__kicker">{t("update.restarting")}</span>
              <span class="up-orb__version">{update()?.version}</span>
            </Match>
            <Match when={update()}>
              {(u) => (
                <>
                  <span class="up-orb__kicker">{t("update.newVersion")}</span>
                  <span class="up-orb__version">
                    <Odometer from={u().current} to={u().version} delay={150} />
                  </span>
                  <span class="up-orb__from">{t("update.from", { version: u().current })}</span>
                </>
              )}
            </Match>
          </Switch>
        </div>
      </div>

      <div class="up-body">
        <Switch>
          <Match when={updateState().phase === "checking"}>
            <h2 class="up-title">{t("update.looking")}</h2>
            <p class="up-sub">{t("update.looking.sub")}</p>
          </Match>
          <Match when={updateState().phase === "current"}>
            <h2 class="up-title">{t("update.current")}</h2>
            <p class="up-sub">
              <Branded text="update.current.sub" version={__APP_VERSION__} />
            </p>
          </Match>
          <Match when={updateState().phase === "failed" && !update()}>
            <h2 class="up-title">{t("update.checkFailed")}</h2>
            <p class="up-sub up-sub--warn">{failure()}</p>
          </Match>
          <Match when={update()}>
            {(u) => (
              <>
                <h2 class="up-title">
                  <Branded text={titleOf()} version={u().version} />
                </h2>
                <Show when={updateState().phase === "failed"}>
                  <p class="up-sub up-sub--warn">{failure()}</p>
                </Show>
                <Show
                  when={coming().length}
                  fallback={<p class="up-sub">{t(list.loading ? "update.readingNotes" : "update.noNotes")}</p>}
                >
                  <ul class="up-coming">
                    <For each={coming().slice(0, SHOWN)}>
                      {(title, i) => (
                        <li style={{ "--i": String(i()) }}>
                          <span class="up-coming__dot" />
                          {title}
                        </li>
                      )}
                    </For>
                    <Show when={coming().length > SHOWN}>
                      <li class="up-coming__more" style={{ "--i": String(SHOWN) }}>
                        {t("agents.more", { count: coming().length - SHOWN })}
                      </li>
                    </Show>
                  </ul>
                </Show>
              </>
            )}
          </Match>
        </Switch>
      </div>

      <div class="up-actions">
        <Show when={update() && kind()}>
          {(k) => (
            <p class="up-note">
              {updateState().phase === "installing" && ["deb", "rpm"].includes(k().kind)
                ? t("update.password")
                : toldText(k().note)}
            </p>
          )}
        </Show>
        <div class="up-buttons">
          <Switch>
            <Match when={updateBusy()}>
              <span class="up-busy">{t("update.dontClose")}</span>
            </Match>
            <Match when={updateState().phase === "current"}>
              <button type="button" class="wn-btn" onClick={openWhatsNew}>
                {t("update.whatsNewIn", { version: __APP_VERSION__ })}
              </button>
              <button type="button" class="up-go" onClick={props.onClose}>
                {t("update.done")}
              </button>
            </Match>
            <Match when={update()}>
              {(u) => (
                <>
                  <button type="button" class="wn-btn" onClick={props.onClose}>
                    {t("update.later")}
                  </button>
                  <Show
                    when={kind()?.canInstall !== false}
                    fallback={
                      // A pacman copy updates with the system (the note says how); a download would bypass pacman.
                      <Show when={kind()?.kind !== "pacman"}>
                        <button type="button" class="up-go" onClick={() => openPage(githubReleaseUrl(u().version))}>
                          {t("update.download")} <ArrowOut />
                        </button>
                      </Show>
                    }
                  >
                    <button type="button" class="up-go" onClick={() => void installUpdate()}>
                      {t(updateState().phase === "failed" ? "update.tryAgain" : "update.now")}
                    </button>
                  </Show>
                </>
              )}
            </Match>
            <Match when={true}>
              <button type="button" class="wn-btn" onClick={props.onClose}>
                {t("update.close")}
              </button>
              <Show when={updateState().phase === "failed"}>
                <button type="button" class="up-go" onClick={() => void checkForUpdate(true)}>
                  {t("update.tryAgain")}
                </button>
              </Show>
            </Match>
          </Switch>
        </div>
      </div>
    </div>
  );
}

/** The card's title for what the update is doing. */
function titleOf(): BrandedText {
  const { phase } = updateState();
  if (phase === "downloading" || phase === "installing" || phase === "restarting") return `update.titleOf.${phase}`;
  return "update.titleOf.available";
}

function downloaded(): string {
  const s = updateState();
  if (s.phase !== "downloading") return "";
  const got = decimal(s.downloaded / MB, 1);
  return s.total ? t("update.progress", { got, total: decimal(s.total / MB, 1) }) : `${got} MB`;
}

function failure(): string {
  const s = updateState();
  return s.phase === "failed" ? toldText(s.message.replace(/^Error:\s*/, "")) : "";
}
