import { createMemo, createResource, createSignal, For, Match, onCleanup, onMount, Show, Switch } from "solid-js";
import { t } from "../../lib/i18n";
import { language } from "../../lib/language";
import { releaseList } from "../../lib/updates";
import { isBrowserPreview } from "../../lib/usage";
import { buildTour, type Slide, tourSummary } from "../../lib/whatsNewTour";
import { dragFromBar, whenShown } from "../../lib/windowMode";
import { Aurora } from "./fx";
import Intro from "./Intro";
import { CloseIcon, FeatureCard, FinaleCard, FixesCard, MissingCard } from "./Slides";
import "../../styles/whats-new.css";
import "../../styles/whats-new-cards.css";
import "../../styles/whats-new-finale.css";

type Props = {
  /** The version last seen (null: show `to` alone). */
  from: string | null;
  to: string;
  onClose: () => void;
};

/** One card of the deck; it flies in from the side it was reached from. */
function Card(props: { slide: Slide; dir: "next" | "back"; catchUp: boolean; to: string }) {
  const s = props.slide;
  return (
    <article class={`wn-card wn-card--${s.kind} wn-card--${props.dir}`}>
      <Switch>
        <Match when={s.kind === "feature" && s}>{(f) => <FeatureCard slide={f()} catchUp={props.catchUp} />}</Match>
        <Match when={s.kind === "fixes" && s}>{(f) => <FixesCard slide={f()} catchUp={props.catchUp} />}</Match>
        <Match when={s.kind === "missing" && s}>{(m) => <MissingCard slide={m()} />}</Match>
        <Match when={s.kind === "finale" && s}>{(f) => <FinaleCard slide={f()} to={props.to} />}</Match>
      </Switch>
    </article>
  );
}

/** Where the tour is: a bar per page, each one a way to jump there. */
function Steps(props: { count: number; at: number; onGo: (i: number) => void }) {
  return (
    <div class="wn-steps" role="tablist" aria-label={t("whatsNew.pages")}>
      <For each={Array.from({ length: props.count }, (_, i) => i)}>
        {(i) => (
          <button
            type="button"
            role="tab"
            class={`wn-step${i < props.at ? " is-done" : ""}${i === props.at ? " is-current" : ""}`}
            aria-selected={i === props.at}
            aria-label={t("whatsNew.page", { n: i + 1, total: props.count })}
            onClick={() => props.onGo(i)}
          />
        )}
      </For>
    </div>
  );
}

/**
 * What's new: an intro that rolls the version up to the new one, then a deck
 * with a card per feature, the fixes, and a finale that thanks contributors.
 * Notes come from GitHub (Rust caches them for offline launches); the intro
 * plays while they load. Arrow keys, swipes and the bars move between cards.
 */
export default function WhatsNew(props: Props) {
  const [list] = createResource(() => releaseList(props.to).catch(() => []));
  const tour = createMemo(() => buildTour(list() ?? [], props.from, props.to, language()));
  const slides = () => tour().slides;
  const [touring, setTouring] = createSignal(false);
  const [index, setIndex] = createSignal(0);
  const [dir, setDir] = createSignal<"next" | "back">("next");
  // Animations wait for the window: a login start keeps it hidden in the tray.
  const [live, setLive] = createSignal(false);
  const last = () => index() >= slides().length - 1;

  const go = (to: number) => {
    const n = Math.max(0, Math.min(slides().length - 1, to));
    setDir(n >= index() ? "next" : "back");
    setIndex(n);
  };
  const next = () => {
    if (!touring()) setTouring(true);
    else if (last()) props.onClose();
    else go(index() + 1);
  };
  const back = () => {
    if (touring() && index() === 0) setTouring(false);
    else if (touring()) go(index() - 1);
  };

  let startX: number | null = null;
  onMount(() => {
    if (isBrowserPreview) setLive(true);
    else whenShown(() => setLive(true));
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") props.onClose();
      else if (e.key === "ArrowRight") next();
      else if (e.key === "ArrowLeft") back();
    };
    window.addEventListener("keydown", onKey);
    onCleanup(() => window.removeEventListener("keydown", onKey));
  });

  return (
    <div class={`wn${live() ? " is-live" : ""}`}>
      <Aurora />
      {/* biome-ignore lint/a11y/noStaticElementInteractions: drags the window by its top bar, as the panel's header does; nothing to do from the keyboard */}
      <header class="wn-top" onMouseDown={dragFromBar}>
        <Show
          when={touring()}
          fallback={
            <span class="wn-top__brand">
              <span class="wn-wordmark">tokai</span> · {t("whatsNew.name")}
            </span>
          }
        >
          <Steps count={slides().length} at={index()} onGo={go} />
        </Show>
        <button
          type="button"
          class="wn-close"
          aria-label={t("whatsNew.close")}
          title={t("update.closeHint")}
          onClick={props.onClose}
        >
          <CloseIcon />
        </button>
      </header>

      <Show
        when={touring()}
        fallback={
          <Intro
            from={props.from}
            to={props.to}
            live={live()}
            loading={list.loading}
            summary={tourSummary(tour(), props.from, list.loading)}
            onStart={next}
          />
        }
      >
        <section
          class="wn-stage"
          aria-label={t("whatsNew.oneByOne")}
          onPointerDown={(e) => (startX = e.clientX)}
          onPointerUp={(e) => {
            const dx = startX === null ? 0 : e.clientX - startX;
            startX = null;
            if (Math.abs(dx) > 56) (dx < 0 ? next : back)();
          }}
        >
          <div class="wn-deck wn-deck--2" aria-hidden="true" />
          <div class="wn-deck wn-deck--1" aria-hidden="true" />
          <Show keyed when={slides()[index()]}>
            {(s) => <Card slide={s} dir={dir()} catchUp={tour().versions.length > 1} to={props.to} />}
          </Show>
        </section>
        <nav class="wn-nav" aria-label={t("whatsNew.name")}>
          <button type="button" class="wn-nav__back" onClick={back}>
            {t("whatsNew.back")}
          </button>
          <span class="wn-nav__count">
            {index() + 1} / {slides().length}
          </span>
          <button type="button" class={`wn-nav__next${last() ? " is-final" : ""}`} onClick={next}>
            {t(last() ? "whatsNew.start" : "whatsNew.next")}
          </button>
        </nav>
      </Show>
    </div>
  );
}
