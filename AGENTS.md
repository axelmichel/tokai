# AGENTS

Guidance for coding agents working on Tokai.

## Architecture boundaries

- **Rust (`src-tauri`)** owns tray, global shortcut, window show/hide/position, and (later) provider collection.
- **SolidJS (`src`)** owns panel UI, theme application, and presentation of a `UsageSnapshot`.
- Mock data in `src/mocks/usage.ts` is for the plain-browser preview only. Inside the app a failed refresh keeps the last real snapshot (or shows a loading/error note); it never falls back to mock numbers. Live data comes from Rust `get_usage_snapshot`, which runs collection off the main thread.

## Provider adapters

Place collectors under:

```text
src-tauri/src/providers/
  snapshot.rs          # UsageSnapshot IPC contract
  mod.rs               # UsageProvider trait + merge
  collect.rs           # all providers in parallel with a deadline; a read still running is skipped, never started twice
  claude/oauth.rs      # live GET /api/oauth/usage (preferred)
  claude/local.rs      # ~/.claude.json cache (fallback)
  claude/console_cost.rs # API row: Console spend from /v1/organizations/analytics/cost with Tokai's own Admin key (opt-in, Settings)
  codex/mod.rs         # live GET chatgpt.com/backend-api/wham/usage, session-log fallback
  codex/map.rs         # 5-hour / weekly windows, credits, ChatGPT plan -> account type
  cursor/              # local state.vscdb session + GetCurrentPeriodUsage; Stripe view + credit grants for credits and plan status
    safe_storage.rs    #   token encrypted at rest (cursor-safe-storage:v1): AES-256-GCM, key from Local State via DPAPI, Windows only, read-only
  opencode/            # OpenCode Go meters: auth.json key -> opencode.ai/zen/go/v1/usage
  agy/                 # Antigravity: agy -p /usage (no model call), cached 5 minutes; runs in its own process group, ended whole on a timeout
  meter.rs             # shared bundle for plans that report only percent meters
  reset_feed.rs        # public agentresets.com feed (no sign-in), read only while its opt-in alerts are on
  history/             # measured token history for Analytics (get_usage_history)
    claude.rs          #   Claude Code transcripts, deduped by message id + request id; files read on up to 8 threads, counted in file order
    claude_line.rs     #   one typed parse per transcript line (tokens, project, leak counts); tool inputs other than a shell command are skipped, never built
    codex.rs           #   Codex session logs, deltas of running totals
    cursor.rs          #   Cursor dashboard usage events
    sessions.rs        #   get_active_sessions: one row per source in SOURCES; Claude/Codex bounded head/tail reads of recent transcripts, OpenCode/agy read-only SQLite queries limited to the last 30 minutes (their readers sit in opencode.rs and agy.rs)
    opencode.rs        #   OpenCode assistant messages (opencode.db, read-only)
    agy.rs             #   Antigravity conversations (SQLite + protobuf, resumed by row)
    sqlite.rs          #   read-only opens that create no -wal/-shm files
    tail.rs            #   bounded reads of big logs: window, tail, lines, last event time
    leaks.rs           #   per-session leak counts (caller reads, wakeups, turns, prompts) from the same tail read
    agents.rs          #   subagents of active sessions: Claude <session>/subagents, Codex parent_thread_id
    stats.rs           #   per-session stats on each history file cursor: active slots (agent peaks) and lifetime leak counts (Checkup ranking)
```

Checkup (Analytics → Checkup) lives outside `providers/` in `src-tauri/src/checkup/`: `judge.rs` checks Claude Code `settings.json` and Codex `config.toml` against Token Furnace's targets; `repair.rs` is Auto Fix. Auto Fix is the only code that writes another tool's file: only those two settings files, only on an explicit click, always after a `<file>.tokai-backup[.n]` copy. It never touches sign-ins.

The only secret Tokai stores is its own: a Console Admin key the user pastes in Settings → Claude Console spend, kept in an owner-only file (`console-admin-key` in Tokai's config folder, written by `paths::write_private`), sent only to the cost endpoint, never logged or echoed back beyond its last four characters. It is not another tool's sign-in; keep it that way.

**Updates** (`src-tauri/src/update/`): `tauri-plugin-updater` reads `releases/latest/download/latest.json` and refuses anything not signed with the key whose public half is in `tauri.conf.json` (the private key and its password are the repository secrets `TAURI_SIGNING_PRIVATE_KEY` / `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`; never commit them). The panel asks for checks (`src/lib/updates.ts`: 20 s after launch, then every 6 hours, while Settings → Updates allows) and installs only on a click; checks and downloads are async commands, never on the main thread. Each package updates as itself (AppImage in place, `.deb`/`.rpm` through `pkexec`, NSIS/MSI passive, macOS `.app`); a build from none of them checks but never installs. Release notes come from the public GitHub releases API (`update/notes.rs`, cached in `release-notes.json` for offline launches), parsed by `src/lib/releaseNotes.ts`, which the site's What's new page (`scripts/release-page.mjs`) shares, so it keeps no imports. The update card and What's new (`src/features/updates/`, `src/features/whatsnew/`) take the panel's place (`src/lib/takeover.ts`, sized by `createPanelFit`) or open as a dialog over Analytics. What's new opens on the first launch on a newer version than `tokai.whatsnew.seen`, never on a first install; links open only Tokai's site and GitHub (`update::open_page`).

`tokai --mcp` (`src-tauri/src/mcp.rs`) serves MCP on stdio instead of opening the panel, with two read-only tools: `usage_report` (all collectors, history and live sessions; the weekly pace comes from `pace.rs`, the same estimate as the spike alert and the Live gauge) and `banked_resets` (the Claude and Codex collectors, `providers::collect_sources`). `tokai --json [days]` prints `usage_report` once. Keep both read-only and portless; they never redeem a reset.

Each adapter implements `UsageProvider` and returns a `ProviderBundle` that merges into `UsageSnapshot` (`src/lib/types.ts`). Prefer event-driven collection over polling. Never call an LLM solely to measure usage. For Claude, prefer the OAuth usage endpoint Claude Code itself uses; keep the local cache only as redundancy.

Human-facing Claude account / plan / API setup lives in [`docs/claude-accounts.md`](docs/claude-accounts.md). Keep that doc in sync when pockets or credentials change.
Codex account types and sources live in [`docs/codex-accounts.md`](docs/codex-accounts.md). Where each sign-in lives on Linux, macOS, and Windows is in [`docs/platforms.md`](docs/platforms.md).

**Read-only sign-ins.** Tokai never refreshes, rewrites, or deletes another tool's credentials (Claude Code, Codex, Cursor, OpenCode, Antigravity). Rotating a refresh token can sign that tool out; OpenAI's are single use. An expired token means: show the last figures with their age and ask the user to open the tool. `read_only_tests` in `providers/mod.rs` guards this.

**Paths.** Use `providers::paths` (home, config, cache per OS), never `$HOME` directly: Windows has no `HOME`. OS credential stores go through `providers::secrets` (read-only). Cursor's database is read with the bundled SQLite (`rusqlite`), not a `sqlite3` binary.

## Accounting rules

- Do not combine unrelated subscription limits into one percentage
- Claude header: account type first (Individual, Team, Enterprise, API), then the option inside that type (Individual: Free, Pro, Max, Ultra). API is its own chip plus a bottom meter, never merged into the plan ring or concatenated onto Individual
- Extra Credits (plan overage) and Console API credits are different wallets
- Console API fill needs Usage & Cost Analytics (`/v1/organizations/analytics/cost`) with Admin/`org:admin`; Claude Code OAuth alone cannot fill it
- Support provider-specific windows and pools
- Distinguish reported / measured / estimated / unavailable data when real collectors exist
- Show last successful sync time when live data arrives
- The panel saves the last complete snapshot (`tokai.snapshot.v1` in localStorage) and opens on it, dimmed, until the refresh lands. No saved snapshot means a first launch: every tool shows "Checking…" and fills in as `get_usage_snapshot` emits `usage-partial` events (snapshots with `pending` providers). All shows only tools the user has, from the first launch on: a tool that is not set up shows "Checking…" while a first launch looks for it, then drops out. The tab bar shows only tools the user has (set up, working or failing); a tool that is not set up gets no tab, and Analytics → Sources lists it with its setup step. With four or more tool tabs, unselected ones shrink to their logo
- Every request has a timeout, and providers collect in parallel: one slow provider must not stall the others
- Counts and balances with no cap (credits, limit resets, uncapped spend) are values, never bars, in the quick panel. Analytics draws limit resets as expiry bars
- The All tab's "Use … now · Next: …" line (`src/lib/useFirst.ts`) is presentation only: it ranks main limits already in the snapshot, room left now with the soonest reset first among those resetting within a week. Its banner figures are the limit's own; any pace projection is labeled estimated. Blocked means the main limit or a whole-tool limit (session, 5-hour, "Weekly"/"Monthly" cap) is spent; a full side pool (Grok Bot weekly, Fable weekly) is a caveat, never a block. It never suggests a tool that is failing, blocked now or showing saved figures, never counts money rows, and never reorders the tabs
- Reads follow the user's interval, plus one read 5 s after the soonest limit reset (`createRefreshSchedule` in `src/lib/resetTimers.ts`; reset reads at least 30 s apart). Between reads the panel and Analytics work "resets in" out from `resetsAt` (`liveSnapshot` in `src/lib/liveResets.ts`, Rust's countdown format), redrawing only when the text changes; the tray follows reads only, so ring menus are not rebuilt every minute. "Limit reached" adds the clock time the tool is back (`src/lib/resetClock.ts`), never an invented one
- Even pace is one rule (`limitPace`, `src/lib/limitPace.ts`) for the panel's bars and Analytics → Limits. Analytics' sidebar and legends list the tools the user has (`presentSources`: set up, or with measured tokens); the others sit muted at the bottom of the sidebar and open Sources
- The Live quota chart draws one chart per reset schedule when one tool's limits reset on different ones (`bySchedule` in `liveShared.ts`; Cursor's monthly pools together, Grok Bot weekly alone). Limits Tokai only sees as a percentage (Cursor's pools) get no "used" curve: their tokens cannot be split per pool, so a line would be invented (#70)
- Token history is read from the tools' own records, never stored by Tokai as its own history. Logs are large (gigabytes): readers resume from a per-file offset kept in `~/.cache/tokai/history-*.json` and read only appended lines
- A provider that is not installed or not signed in returns `ProviderError::Missing` with a setup step the user can follow ("Install Codex, then run codex login."). Any other error means it is set up but failing. The UI keys off that difference (`ProviderStatus`)

## Releases and the site

- The git tag is the version. `.github/workflows/release.yml` stamps it into every file with `scripts/set-version.mjs`, builds all three platforms into a draft release and undrafts it when all succeed. Never hand-edit versions in one file only. Before tagging, run `npm run version:set <version>` and commit the result, so a build from the checkout (`tauri dev`) shows the same version as the release.
- Every release has notes; never publish one with only the install text. As soon as the release is published, put a hand-written **What's new in X.Y.Z** above the install text (running copies are offered the update at once, and their What's new and the site's What's new page read this heading; keep its `### Features` / `### Fixes` / `### Docs` sections and `- **Lead.** Text` items, which they parse): features, fixes and docs in user terms, each outside contributor thanked by GitHub handle for what they built. The release workflow adds **What's Changed** (the pull requests merged since the last published release, from GitHub's generated notes) and a **Contributors** line naming every PR author. Check both are there before announcing the release.
- The download page and the install scripts live in `site/` and deploy to GitHub Pages (`.github/workflows/pages.yml`, assembled by `scripts/build-site.mjs`). The install scripts pick assets by name (`_universal.dmg`, `_x64-setup.exe`, `_amd64.deb`, `.x86_64.rpm`, `_amd64.AppImage`); change them together with the bundle targets.
- The landing page's live demos (`site/demo.js`) run the app's own web build on its sample data from `demo/`, built by the Pages workflow from the **latest stable release tag** (never `main`), so the demo matches what people download. Each tour clicks real UI (panel tabs, Analytics sources, the burn picker, Checkup's Auto Fix list, which it only opens and cancels); when those labels or classes change, update the tours in the same PR. The release workflow starts the Pages workflow after publishing. Locally: `npm run site:demo && node scripts/build-site.mjs`, then serve `_site/`.
- Release builds sign every installer for the updater (`createUpdaterArtifacts`) and attach `latest.json`; without the signing secrets the build fails. Rotating the key strands every installed copy on its old version: they would refuse the new signature.
- CI (`ci.yml`) plans first (`scripts/ci-plan.mjs`): the platform jobs' steps run unless only docs, the site or Markdown changed, or a merge pushed to `main` already passed as that exact merge on its PR (the PR run leaves a `ci-verified-<main sha>` artifact). The jobs themselves always run, because the required checks are their names. A merge that changes `Cargo.lock` or a workflow always builds, and so does the Monday run (and a run by hand): only `main`'s caches are read by every PR, so `main` must save new ones whenever their keys change (dependencies, workflow env, a new stable Rust). Keep these rules conservative: a new kind of file the app or its checks read must build.
- Release builds restore a dependency cache that only `main` saves (`shared-key: release-<platform>`), kept warm by the Monday build-only run of `release.yml`: caches a tag saves are invisible to the next tag.
- The app identifier is `io.github.rsaz.tokai`. Changing it moves every user's settings and data.

## Editing norms

- Keep the quick panel compact; do not turn Milestone A into a dashboard
- Prefer native CSS + theme tokens over heavy UI libraries
- Background colors come from theme variables set in `src/lib/theme.ts` (`--tokai-panel-bg`, `--tokai-window-bg`, …), never hard-coded hex, so translucency and themes apply everywhere
- Never make the Linux window transparent: WebKitGTK stops repainting. Linux translucency is whole-window opacity (`set_window_opacity`); only macOS/Windows configs set `transparent: true`
- Keep text readable (Settings, on by default) raises translucent opacity to the lowest value where theme text and meter colors keep their contrast (`src/lib/readability.ts`). The backdrop comes from `sample_backdrop` (`src-tauri/src/backdrop.rs`): gray-level percentiles of thin bands just outside the window, read only on X11 sessions, only while the window shows, never stored or logged. Wayland (XWayland cannot see Wayland pixels), macOS and Windows report `unsupported` and use the floor for any desktop. Do not add a screenshot portal or screen-recording permission for this
- Linux runs through XWayland (`linux_display_defaults` in `lib.rs`): native Wayland cannot place the panel or keep it on top. A session `GDK_BACKEND` that puts Wayland first (Hyprland's `wayland,x11,*`) is reordered to x11 first while `DISPLAY` is set (`gdk_backend`); `TOKAI_GDK_BACKEND` is the user's override for Tokai alone. Round corners come from an X11 window shape (`set_panel_shape`), not transparency. Only an X11 session, GNOME and KDE clip an XWayland window to its shape; elsewhere (Hyprland, Sway, …) the cut-away corners would show black, so `shape_honored` (`window/rules.rs`) skips the shape and the panel draws square (`tokai-square-panel`), leaving rounding to the compositor (#93). Those `Bare` compositors (`rules::compositor`, cached in `window/session.rs`) also move focus with the mouse, so there the unpinned panel folds on focus loss only after the pointer has been over it since it showed (`panel_visited`, reported by the page). The panel is placed and capped inside the usable area (`usable_rect`, `panel_height_cap`): the work area GTK reports, less the bars Hyprland reserves, read from Hyprland's IPC socket on a background thread (`window/hypr.rs`; its XWayland publishes no work area); `fit_panel_height` returns the cap and the page scrolls its lists inside it (#95)
- GTK only on the main thread. Plugin callbacks (single-instance second launch, global shortcut) run on other threads on Linux, so they post window work with `run_on_main_thread` and never wait for it. Touching GTK elsewhere corrupts the heap: hundreds of `tokai --toggle` launches crashed the old code every time
- Nothing on the main thread waits on D-Bus or the network: sync commands run there. The tray-host check runs on a background thread (`tray::watch_host`); `tray_mode()` only reads a flag
- Log with `log!(...)`, never `eprintln!`, which panics (and aborts a release build) when the terminal that started Tokai is gone. `check-arch.mjs` enforces it
- Tray mode (`tray.rs`; what it shows is in `tray/status.rs`; the Settings switch for the icon and Start at login is `tray/prefs.rs`, saved in `tray.json` in Tokai's config folder): with a tray to come back to, dismissing the panel hides it there (`window.hide()`, skip taskbar); without one, the panel minimizes and the X quits. On Linux a tray exists only when `org.kde.StatusNotifierWatcher` is on the session bus, checked every 5 seconds in the background. The tray tooltip and icon change only when their value does. Linux trays do not report clicks, so every action must be in the tray menu. The icon can be turned off in Settings: it is hidden (`set_visible(false)`), `tray_mode()` turns false so Tokai acts as with no tray, macOS gets its Dock icon back, and turning it on shows it again with the last figures. Anything in the tray menu that matters must also exist outside it (Start at login is in Settings). Linux trays show no tooltip either (`tray-icon` ignores it there), so the same figures are the menu's first, disabled line (`STATUS_ITEM`, the `menu` text from `trayStatus`). The tooltip stays within 127 UTF-16 units (Windows keeps 128 with the closing null and cuts mid-word); `trayStatus` drops detail to fit, never a tool. When a tray host appears, `watch_host` puts the last wanted warning dot on at once (main thread). Every tray menu shares one handler, set once in `setup` (`app.on_menu_event`): Tauri keeps a handler for good, so one set on each rebuilt icon would run twice
- Tool rings (Settings → Tray, off by default; `tray/rings.rs`): a ring per tool in place of the Tokai icon, which is hidden while any ring shows and shown again when none does (`main_icon`); none while the tray icon is off. Tray icons are built once, then shown and hidden (`set_visible`), never removed and built again: on Linux a removed icon stays registered under its name (the tray library only marks it passive), and one built again with that name never shows. The panel draws each ring for 16–32 px slots (`src/lib/trayIcons.ts`; 32 px, 64 on HiDPI, since tray hosts shrink a large picture badly) and sends pixels only when the picture changed; the rule is `trayRing` in `src/lib/trayRings.ts`: the ring's color is its limit's bar color in the panel (`usageLevel`: green under 50%, amber from 50%, red from 80%), amber early when use is ahead of an even pace, the white notch marks today's even share, and the red `!` shows only while the tool is blocked (`blockedNow`, the Use-first rule: a full side pool never raises it). The All tab says "Limit reached" on a blocked tool by the same rule. Each ring's limits head its menu on every platform. Windows and macOS also show a hover card (`tray/tip.rs`, `?view=tip`) after a short delay; its window is made on its own thread when the first ring shows, never inside a tray event or a sync command (Tauri's window creation deadlocks there on Windows), and never on Linux, whose trays report no hover. If the window cannot be made the rings get native tooltips instead. Keep the default Linux tray backend: `linux-ksni` gives tooltips and left clicks but waits on D-Bus from the main thread at every create, update and remove
- Linux is the verified target for Milestone A
- Do not expand scope into SQLite history, auth, or packaging unless asked. Notifications exist only as the opt-in alerts in `src-tauri/src/alerts.rs`; keep new alert conditions inside that module and its `evaluate` tests
