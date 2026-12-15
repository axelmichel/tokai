import { For } from "solid-js";
import InfoTip from "../../components/InfoTip";
import { readability } from "../../lib/backdrop";
import type { Layout } from "../../lib/layout";
import { effectiveOpacity } from "../../lib/readability";
import { type Appearance, MIN_OPACITY, WHOLE_WINDOW_OPACITY } from "../../lib/theme";
import ClaudeAccountsSection from "./ClaudeAccountsSection";
import ConsoleSpendSection from "./ConsoleSpendSection";
import LayoutSection from "./LayoutSection";
import NotificationsSection from "./NotificationsSection";
import ThemePicker from "./ThemePicker";
import TraySection from "./TraySection";
import UpdatesSection from "./UpdatesSection";

type RefreshOption = { ms: number; label: string };

function cacheFolder(): string {
  const ua = navigator.userAgent;
  if (/Mac/i.test(ua)) return "~/Library/Caches/tokai";
  if (/Win/i.test(ua)) return "%LOCALAPPDATA%\\tokai";
  return "~/.cache/tokai";
}

export default function SettingsPane(props: {
  themeId: string;
  onThemeChange: (themeId: string) => void;
  appearance: Appearance;
  onAppearanceChange: (next: Appearance) => void;
  refreshMs: number;
  refreshOptions: readonly RefreshOption[];
  onRefreshInterval: (ms: number) => void;
  layout: Layout;
  onLayoutChange: (next: Layout) => void;
}) {
  const percent = () => Math.round(props.appearance.opacity * 100);
  const readableHint = () => {
    const a = props.appearance;
    if (!a.readable) return "Off: Tokai uses exactly the opacity above.";
    const info = readability();
    if (!a.translucent || !info) return "Raises opacity when the desktop behind Tokai would wash the text out.";
    const now = Math.round(effectiveOpacity(a, info.floor) * 100);
    const least = `at least ${Math.round(info.floor * 100)}% (now ${now}%)`;
    if (info.fromDesktop) return `Follows the desktop around Tokai: opacity stays ${least}.`;
    if (!info.supported)
      return `This desktop does not let Tokai see what is behind it, so opacity stays ${least}, readable on any background.`;
    return `Opacity stays ${least} until Tokai can read the desktop.`;
  };

  return (
    <div class="settings-pane">
      <h1 class="analytics__title">Settings</h1>
      <p class="analytics__subtitle">Saved on this computer. Changes apply to the panel and this window right away.</p>

      <section class="card settings-section">
        <h2 class="card__title">Appearance</h2>

        <div class="setting">
          <div class="setting__text">
            <span class="setting__label">Theme</span>
            <span class="setting__hint">Chart colors stay readable on every theme.</span>
          </div>
        </div>
        <ThemePicker value={props.themeId} onChange={props.onThemeChange} />

        <div class="setting setting--divided">
          <div class="setting__text">
            <span class="setting__label" id="translucent-label">
              Translucent window
              <InfoTip
                text={
                  WHOLE_WINDOW_OPACITY
                    ? "See your desktop through Tokai. On Linux the window manager fades the whole window, text included, because Linux WebKit cannot draw see-through backgrounds reliably. Needs a compositing desktop (GNOME and KDE both are)."
                    : "See your desktop through Tokai. Backgrounds turn see-through while text stays solid."
                }
                label="About translucency"
              />
            </span>
            <span class="setting__hint">
              {WHOLE_WINDOW_OPACITY
                ? "On Linux the whole window fades, text included."
                : "Backgrounds turn see-through; text stays solid."}
            </span>
          </div>
          <button
            type="button"
            role="switch"
            class={`switch${props.appearance.translucent ? " is-on" : ""}`}
            aria-checked={props.appearance.translucent}
            aria-labelledby="translucent-label"
            onClick={() =>
              props.onAppearanceChange({ ...props.appearance, translucent: !props.appearance.translucent })
            }
          >
            <span class="switch__knob" />
          </button>
        </div>

        <div class={`setting${props.appearance.translucent ? "" : " is-disabled"}`}>
          <div class="setting__text">
            <label class="setting__label" for="opacity-range">
              Opacity
            </label>
            <span class="setting__hint">Lower is more see-through.</span>
          </div>
          <div class="setting__range">
            <input
              id="opacity-range"
              type="range"
              min={Math.round(MIN_OPACITY * 100)}
              max="100"
              step="5"
              value={percent()}
              disabled={!props.appearance.translucent}
              onInput={(e) =>
                props.onAppearanceChange({
                  ...props.appearance,
                  opacity: Number(e.currentTarget.value) / 100,
                })
              }
            />
            <span class="setting__value">{percent()}%</span>
          </div>
        </div>

        <div class={`setting${props.appearance.translucent ? "" : " is-disabled"}`}>
          <div class="setting__text">
            <span class="setting__label" id="readable-label">
              Keep text readable
            </span>
            <span class="setting__hint" aria-live="polite">
              {readableHint()}
            </span>
          </div>
          <button
            type="button"
            role="switch"
            class={`switch${props.appearance.readable ? " is-on" : ""}`}
            aria-checked={props.appearance.readable}
            aria-labelledby="readable-label"
            disabled={!props.appearance.translucent}
            onClick={() => props.onAppearanceChange({ ...props.appearance, readable: !props.appearance.readable })}
          >
            <span class="switch__knob" />
          </button>
        </div>
      </section>

      <section class="card settings-section">
        <h2 class="card__title">Refresh</h2>
        <div class="setting">
          <div class="setting__text">
            <label class="setting__label" for="refresh-every">
              Read usage every
            </label>
            <span class="setting__hint">
              Limits for all tools. Claude's live usage is read at most every 3 minutes, whatever this says.
            </span>
          </div>
          <select
            id="refresh-every"
            class="theme-picker__select"
            value={String(props.refreshMs)}
            onChange={(e) => props.onRefreshInterval(Number(e.currentTarget.value))}
          >
            <For each={props.refreshOptions}>{(o) => <option value={o.ms}>{o.label}</option>}</For>
          </select>
        </div>
        <div class="setting">
          <div class="setting__text">
            <span class="setting__label">Token history</span>
            <span class="setting__hint">Read when Analytics opens, then every 5 minutes while it stays open.</span>
          </div>
        </div>
      </section>

      <LayoutSection layout={props.layout} onLayoutChange={props.onLayoutChange} />

      <TraySection />

      <NotificationsSection />

      <ClaudeAccountsSection />
      <ConsoleSpendSection />

      <UpdatesSection />

      <section class="card settings-section">
        <h2 class="card__title">Your data</h2>
        <ul class="settings-facts">
          <li>
            Tokai reads each tool's sign-in read-only. It never changes, refreshes or stores another tool's tokens. The
            only key it keeps is a Console Admin key you paste under Claude Console spend, in a file only you can read.
          </li>
          <li>
            Logs on this computer are read in place. Nothing is uploaded; the only requests are to each tool's own usage
            service, plus the public reset feed at agentresets.com when its alerts are on, your ntfy or Telegram channel
            when you switch one on, Anthropic's Cost Analytics when you save a Console Admin key, and GitHub for Tokai's
            own updates and release notes (Settings → Updates).
          </li>
          <li>
            Its own cache (the last live Claude reading and the token-history index) is in <code>{cacheFolder()}</code>.
            Deleting that folder is safe; Tokai rebuilds it.
          </li>
        </ul>
      </section>
    </div>
  );
}
