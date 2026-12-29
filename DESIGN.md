# Tokai design

## Surfaces

Screenshots (browser preview, sample data) live in [`docs/screenshots/`](docs/screenshots/).

1. **Quick panel** ([`panel.png`](docs/screenshots/panel.png), first run: [`first-run.png`](docs/screenshots/first-run.png)): tray / `Ctrl+Shift+U` floating utility. Source tabs (All, Claude, Codex, Cursor, OpenCode, agy) and Open Analytics. Six tabs share the 384 px row by sizing to their content: the last two are short labels (`OpenCode`, `agy`), and the Antigravity tab is named in full everywhere else.
   - **All tab**: one card per provider (Claude, Codex, Cursor, OpenCode, Antigravity). Each card shows the account type with its plan badge, then every limit on one line: label, bar, percent, reset (or a money caption such as `$312 / $400`). API is a bar row after the limits (muted with `–` until its spend can be read). Counts and balances with no cap (credits, uncapped spend, plan status, limit resets) are a label and a value with no bar, in a bottom section below a divider, with **Limit resets always last**. Provider tabs use the same order. No ring: nothing is hidden and nothing is blended. A card's title opens that provider's tab. Percent text stays muted until 50%.
   - **Provider tabs** keep the ring for that provider's tightest limit, with the other limits as rows below.
   - **Missing accounts.** Each provider is *connected*, *not set up* (not installed or not signed in), or *error* (set up, but the read failed). All shows cards only for connected and erroring providers; not-set-up ones collapse into one muted line, `Not connected: Claude · Cursor`, whose names open their tabs. An erroring card stays, with its reason in the warning color. With nothing connected, All shows a short welcome with one setup step per tool. All six tabs always stay (the layout never shifts); a not-set-up tab is dimmed and shows its setup step.
   - Browser preview scenarios: `?mock=none`, `?mock=codex`, `?mock=error` (`src/mocks/scenarios.ts`).
2. **Analytics** (Open Analytics…; [`analytics.png`](docs/screenshots/analytics.png), [`limits.png`](docs/screenshots/limits.png), [`models.png`](docs/screenshots/models.png)): live limits plus measured token history. Nothing in it is invented.
   - **Filters** in one row: sidebar source (All, Claude Code, Codex, Cursor, OpenCode, Antigravity) and range (Today, 7D, 30D) scope everything below.
   - **Usage:** stat tiles (tokens, requests, cache reads, top model); tokens by day (by hour for Today) as stacked columns by source with a hover/focus tooltip; share of tokens as a tall segmented bar; top models; a weekday × hour heatmap on one blue ramp; **Limits now** on the right.
   - **Limits:** every limit with a meter and an **even-pace tick** (how much of the window has passed). "▲ Ahead of pace" when usage runs more than 10 points ahead of time; "■ Limit reached" at 100%. Limit resets are bars that fill as their expiry nears. Uncapped values (credits, spend) are text. A limit that is ahead of pace also says when it would run out ("At this pace (estimated): runs out in ~1d 4h, before the reset"): the weekly limit uses the measured 24-hour rate, other limits the pace they have averaged so far.
   - **Live** (Views → Live; the range filter does not apply): three cards for what is happening now. Everything derived is labelled "estimated", because Tokai keeps no meter history.
     - **Burn rate:** a semicircle gauge for one provider's weekly limit (a ~7-day window whose label starts with "Weekly"; per-model limits are left out). The needle is the burn over the last hour in %/h, the white tick is the ideal pace `(100 − used%) / hours to the reset`, with the multiple of that pace and tokens/h below. The rate is calibrated from measured history: `% per token = weekly used% ÷ tokens measured since the window began`, applied to the last hour's tokens. Green up to 1×, yellow to 2×, red above. A provider with no measured tokens this window shows a note, not a guess. With All Sources it is one arc with a needle per tool in its series color, placed by its multiple of the sustainable pace (1× at the top, logarithmic above it, ending at 10×), and a legend with each tool's multiple and %/h.
     - **Weekly quota:** every provider's weekly limit on one calendar and one 0–100% scale, in plain SVG. Per provider: the estimated used% curve (cumulative measured tokens since the window began, scaled to end at the live meter), a thin even-pace line, and a dashed projection at the last 24 hours' rate to 100% ("runs out Sun 11:54") or to the reset ("resets Wed 15:08"). Colors follow the source.
     - **Active agents:** sessions with activity in the last 30 minutes, from the tail of each tool's transcript: title (the session's name or the first 80 characters of its first prompt, never more message text), source badge, project, model, share of the last hour's tokens, context size (the last turn's input + cache tokens), age and idle time.
   - **Models:** every model with requests, input, output, cache write, cache read, tokens, share.
   - **Tokens** means input + output + cache writes; cache reads are reported separately (they dwarf everything else).
   - **Colors** follow the source, never rank: Claude `#e76624`, Codex `#00a888`, Cursor `#338ced`, OpenCode `#aba232`, Antigravity `#ac61cb`, validated with the dataviz palette script on every theme surface in that order (adjacent CVD ΔE 12.8, normal-vision ΔE 19.4; worst pair over all five, normal vision, ΔE 15.0). Violet beside blue only reaches the adjacent CVD warn band (ΔE 6.1), so the order puts the olive between Cursor and Antigravity. On Nord, Cursor's blue is 2.93:1 and Antigravity's violet 2.55:1 (Gruvbox 2.94:1), so values always also appear as text and in the Models table.
   - Browser preview: `?view=analytics` opens it directly with sample history; add `&tab=sources` or `&tab=settings`, and `&mock=none|codex|error` for account states, `&section=live` for the Live view.
3. **Sources** (Analytics → Sources; [`sources.png`](docs/screenshots/sources.png)): says up front that connecting is automatic: Tokai reads the sign-in each tool already saved, read-only, so there is nothing to click. Each tool shows Account, Usage limits (which service, last read), Token history (which records), Sign-in (where it was found, read-only) and Data quality, each with an ⓘ tooltip. A tool that is not connected shows numbered setup steps instead; one that is failing shows its reason once. **Check again** re-reads limits and history.
4. **Settings** ([`settings.png`](docs/screenshots/settings.png)): theme gallery (10 dark themes, chart colors validated on each surface), translucent window with an opacity slider (40–100%), refresh interval, **Notifications**, and a "Your data" section (read-only sign-ins, nothing uploaded, cache folder).
   - **Translucency per platform.** Transparent WebKitGTK windows do not repaint reliably (half-drawn with compositing off, invisible with it on), so on **Linux** the window stays opaque and the window manager fades the whole window (`_NET_WM_WINDOW_OPACITY` via GTK `set_opacity`), text included. On **macOS and Windows** the window is transparent (`tauri.macos.conf.json`, `tauri.windows.conf.json`) and only the backgrounds take the opacity.
   - **Notifications.** Native OS notifications, off until the master switch is turned on, each condition with its own switch, and a "Send test notification" button. Limit alerts fire once per limit, window and level (the chosen level, default 80%, and 100%); a window reset alert fires when a limit that was at that level starts a new window; a limit reset alert fires when a new one becomes available, with one reminder before it expires (lead time 1 hour to 7 days, default 1 day). Decisions are made in Rust (`src-tauri/src/alerts.rs`) on every refresh, so they fire while the panel is hidden. What was announced is remembered in `~/.cache/tokai/alerts-state.json` (preferences in `~/.config/tokai/alerts.json`), so restarts and refreshes never repeat an alert. State is tracked while alerts are off, and the first snapshot after launch only seeds it, so nothing bursts on startup or when switching on. Clicking a notification does not open the panel: the Linux notification service gives no click event.

5. **Update card and What's new** (`src/features/updates/`, `src/features/whatsnew/`): views that take the panel's place (612 px tall, same width, shape and drag bar) or open as a dialog over Analytics.
   - **Version chip:** the version beside the name opens What's new; while an update waits it becomes the **Update to X.Y.Z** pill (gradient border in the Cursor/Antigravity/Claude colors, a green ping).
   - **Update card:** a ring that holds the new version (rolling up from the current one like an odometer), the feature titles from its notes, one line on what Install does for this package, and **Later / Update now**. Downloading fills the ring with the percent and MB; installing spins it; restarting bursts it.
   - **What's new:** an intro (a ring in the five tool colors closes round the version, which rolls up from the last one seen; tokens burst out), then a deck: a card per feature with a **sigil** (rings drawn from the feature's text, in the colors of the tools it names, so every feature keeps its own picture), one card of fixes and docs per release, a card linking to the site when notes are not written yet, and a finale with contributor chips. Bars at the top jump between cards; arrows, swipes, Back/Next move; Esc closes.
   - Motion: every element's resting style is its last frame, so with reduced motion everything simply shows. Animations wait for the window to show.
   - Browser preview: `?update=1`, `?whatsnew=1`, `?whatsnew=all`.

**Default theme is Tokyo Night.**

## Brand

- Name: Tokai (Token + AI)
- Wordmark: lowercase `tokai`
- Default theme: Tokyo Night; translucency off

## Theme tokens

JSON themes under `src/themes/` drive `--tokai-*`. Default: Tokyo Night. Ten dark themes are selectable in Analytics → Settings.

## Window behavior

- Panel mode: ~400×640, undecorated, always on top, bottom-right
- Analytics mode: ~1120×760, resizable, centered, not always on top
- Back to panel restores panel mode
