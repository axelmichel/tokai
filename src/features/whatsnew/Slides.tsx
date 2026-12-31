import { For, Show } from "solid-js";
import { t } from "../../lib/i18n";
import { type Inline, type NoteItem, plain } from "../../lib/releaseNotes";
import { githubReleaseUrl, openPage, siteNotesUrl } from "../../lib/updates";
import type { Slide } from "../../lib/whatsNewTour";
import { Branded } from "./Branded";
import { Burst, Sigil } from "./fx";
import RichText from "./RichText";

type Of<K extends Slide["kind"]> = Extract<Slide, { kind: K }>;

/** A heading whose words arrive one after another. */
function Words(props: { text: string }) {
  return (
    <For each={props.text.split(/\s+/).filter(Boolean)}>
      {(word, i) => (
        <span class="wn-word" style={{ "--i": String(i()) }}>
          {word}{" "}
        </span>
      )}
    </For>
  );
}

/** Which release a slide belongs to, when What's new covers more than one. */
function VersionTag(props: { version: string; show: boolean }) {
  return (
    <Show when={props.show}>
      <span class="wn-chip wn-chip--version">v{props.version}</span>
    </Show>
  );
}

export function FeatureCard(props: { slide: Of<"feature">; catchUp: boolean }) {
  const title = () => plain(props.slide.item.title ?? []);
  return (
    <>
      <div class="wn-card__head">
        <span class="wn-chip wn-chip--feature">
          <SparkIcon /> {t("whatsNew.new")}
        </span>
        <VersionTag version={props.slide.version} show={props.catchUp} />
        <span class="wn-card__count">{t("whatsNew.count", { n: props.slide.n, total: props.slide.of })}</span>
      </div>
      <div class="wn-card__art">
        <Sigil
          seed={`${props.slide.seed} ${plain(props.slide.item.body)}`}
          label={String(props.slide.n).padStart(2, "0")}
        />
      </div>
      <Show when={title()}>
        <h2 class="wn-card__title">
          <Words text={title()} />
        </h2>
      </Show>
      <div class="wn-card__body">
        <p>
          <RichText runs={props.slide.item.body} />
        </p>
      </div>
    </>
  );
}

function FixRow(props: { item: NoteItem; i: number; icon: "check" | "doc" }) {
  const title = () => props.item.title;
  return (
    <li class="wn-fix" style={{ "--i": String(props.i) }}>
      <span class={`wn-fix__icon wn-fix__icon--${props.icon}`} aria-hidden="true">
        <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
          {props.icon === "check" ? (
            <path class="wn-fix__tick" d="M3.5 8.4 6.6 11.4 12.6 4.8" pathLength="1" />
          ) : (
            <path class="wn-fix__tick" d="M4 2.5h6l2.5 2.5v8.5H4zM6 7h4.5M6 9.5h4.5" pathLength="1" />
          )}
        </svg>
      </span>
      <Show
        when={title()}
        fallback={
          <span class="wn-fix__text">
            <RichText runs={props.item.body} />
          </span>
        }
      >
        {(lead) => (
          <details class="wn-fix__more">
            <summary class="wn-fix__text">
              <RichText runs={lead()} />
            </summary>
            <p class="wn-fix__body">
              <RichText runs={props.item.body} />
            </p>
          </details>
        )}
      </Show>
    </li>
  );
}

export function FixesCard(props: { slide: Of<"fixes">; catchUp: boolean }) {
  return (
    <>
      <div class="wn-card__head">
        <span class="wn-chip wn-chip--fix">
          <WrenchIcon /> {t("whatsNew.fixed")}
        </span>
        <VersionTag version={props.slide.version} show={props.catchUp} />
      </div>
      <div class="wn-card__body wn-card__body--list">
        <Show when={props.slide.fixes.length}>
          <ul class="wn-fixes">
            <For each={props.slide.fixes}>{(item, i) => <FixRow item={item} i={i()} icon="check" />}</For>
          </ul>
        </Show>
        <Show when={props.slide.docs.length}>
          <h3 class="wn-sub">{t("whatsNew.docs")}</h3>
          <ul class="wn-fixes">
            <For each={props.slide.docs}>
              {(item, i) => <FixRow item={item} i={i() + props.slide.fixes.length} icon="doc" />}
            </For>
          </ul>
        </Show>
      </div>
    </>
  );
}

export function MissingCard(props: { slide: Of<"missing"> }) {
  const newest = () => props.slide.versions[0];
  const names = () => props.slide.versions.join(", ");
  return (
    <div class="wn-missing">
      <div class="wn-card__art">
        <Sigil seed={`notes ${names()}`} label="…" />
      </div>
      <h2 class="wn-card__title">
        <Words text={t("whatsNew.missing", { versions: names() })} />
      </h2>
      <p class="wn-card__lede">{t("whatsNew.missing.sub")}</p>
      <div class="wn-missing__actions">
        <button type="button" class="wn-btn" onClick={() => openPage(siteNotesUrl(newest()))}>
          {t("whatsNew.onSite")} <ArrowOut />
        </button>
        <button type="button" class="wn-link" onClick={() => openPage(githubReleaseUrl(newest()))}>
          {t("whatsNew.onGitHub")} <ArrowOut />
        </button>
      </div>
    </div>
  );
}

/** A contributor's monogram, in two tool colors picked from their handle. */
function Person(props: { handle: string; i: number }) {
  const tones = ["claude", "codex", "cursor", "opencode", "agy"];
  const h = [...props.handle].reduce((a, c) => a + c.charCodeAt(0), 0);
  return (
    <button
      type="button"
      class="wn-person"
      style={{
        "--i": String(props.i),
        "--a": `var(--series-${tones[h % 5]})`,
        "--b": `var(--series-${tones[(h + 2) % 5]})`,
      }}
      title={t("whatsNew.person", { handle: props.handle })}
      onClick={() => openPage(`https://github.com/${props.handle}`)}
    >
      <span class="wn-person__avatar" aria-hidden="true">
        {props.handle[0]?.toUpperCase()}
      </span>
      @{props.handle}
    </button>
  );
}

export function FinaleCard(props: { slide: Of<"finale">; to: string }) {
  const thanks = (): Inline[] | undefined => props.slide.thanks[0];
  return (
    <div class="wn-finale">
      <div class="wn-finale__orb">
        <svg viewBox="0 0 120 120" width="112" height="112" aria-hidden="true">
          <circle class="wn-finale__track" cx="60" cy="60" r="50" />
          <circle class="wn-finale__ring" cx="60" cy="60" r="50" pathLength="100" transform="rotate(-90 60 60)" />
          <path class="wn-finale__check" d="M40 61.5 54 75 81 46" pathLength="1" />
        </svg>
        <Burst count={26} delay={700} spread={92} />
      </div>
      <h2 class="wn-card__title wn-finale__title">
        <Words text={t("whatsNew.allSet")} />
      </h2>
      <p class="wn-card__lede">
        <Branded text="whatsNew.running" version={props.to} />
      </p>
      <Show when={props.slide.contributors.length}>
        <p class="wn-kicker">{t("whatsNew.helpFrom")}</p>
        <div class="wn-people">
          <For each={props.slide.contributors}>{(handle, i) => <Person handle={handle} i={i()} />}</For>
        </div>
        <Show when={thanks()}>
          {(runs) => (
            <p class="wn-thanks">
              <RichText runs={runs()} />
            </p>
          )}
        </Show>
      </Show>
      <button type="button" class="wn-link" onClick={() => openPage(githubReleaseUrl(props.to))}>
        {t("whatsNew.fullNotes")} <ArrowOut />
      </button>
    </div>
  );
}

function SparkIcon() {
  return (
    <svg viewBox="0 0 16 16" width="11" height="11" aria-hidden="true">
      <path d="M8 1.5 9.4 6.6 14.5 8 9.4 9.4 8 14.5 6.6 9.4 1.5 8 6.6 6.6Z" fill="currentColor" />
    </svg>
  );
}

function WrenchIcon() {
  return (
    <svg viewBox="0 0 16 16" width="11" height="11" aria-hidden="true">
      <path
        d="M10.8 1.8a3.6 3.6 0 0 0-3.4 4.8L2.2 11.8a1.4 1.4 0 0 0 2 2l5.2-5.2a3.6 3.6 0 0 0 4.8-3.4l-2 2-2-.6-.6-2z"
        fill="currentColor"
      />
    </svg>
  );
}

export function ArrowOut() {
  return (
    <svg viewBox="0 0 16 16" width="11" height="11" aria-hidden="true">
      <path d="M5 11 11 5M6 5h5v5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
    </svg>
  );
}

export function CloseIcon() {
  return (
    <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
      <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" />
    </svg>
  );
}
