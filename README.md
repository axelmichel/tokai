<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" alt="" width="88">
</p>

<h1 align="center">Tokai</h1>

<p align="center">
  <strong>Your AI coding token usage, live.</strong><br>
  Tokens by model and tool, and how much of each plan is left, for Claude Code, Codex, Cursor, OpenCode and Antigravity.
</p>

<p align="center">
  <a href="https://github.com/rsaz/tokai/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/rsaz/tokai?label=release&color=f08a5d"></a>
  <img alt="Linux, macOS and Windows" src="https://img.shields.io/badge/platforms-Linux%20%7C%20macOS%20%7C%20Windows-7aa2f7">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-9ece6a"></a>
</p>

<p align="center">
  <a href="https://rsaz.github.io/tokai/"><strong>Download</strong></a> ·
  <a href="#install">Install from a terminal</a> ·
  <a href="https://rsaz.github.io/tokai/docs/">Guide</a> ·
  <a href="#for-contributors">Contribute</a> ·
  <a href="https://github.com/sponsors/rsaz">Sponsor ♥</a>
</p>

<p align="center">
  <img src="docs/screenshots/panel.png" alt="The Tokai panel: Claude, Codex and Cursor limits, how much of each is used and when each resets" width="290">
  &nbsp;
  <img src="docs/screenshots/live.png" alt="Analytics, Live view: a burn gauge with a needle per tool, weekly quota chart and active agents" width="520">
</p>

<p align="center"><sub>All screenshots use sample data.</sub></p>

---

# For users

## What Tokai does

Coding tools sell you a plan with limits: a 5-hour session, a weekly cap, per-model pools, credits. Tokai keeps all of them in one small panel, so you can use what you pay for without hitting a wall mid-task.

- **See every limit at a glance:** how much is used, when it resets, and whether you are ahead of an even pace.
- **Know which tool to use now:** the panel names the tool with room left whose limit resets soonest, and the one to use next, so nothing you pay for resets unused.
- **Know where your tokens go:** tokens by day, model and tool, read from each tool's own records.
- **Watch the burn live:** your rate against the sustainable pace, a projection of when you run out, and which sessions and subagents are using it.
- **Find what wastes tokens:** Checkup compares your Claude Code and Codex settings with sensible targets, ranks the habits that cost the most over 30 days, and can fix the settings for you, after a backup.
- **Nothing to set up:** Tokai finds the tools you have signed in and shows only those.
- **In your language:** English, Portuguese (Brazil) and Spanish.
- **Private by design:** read-only, local, nothing uploaded. See [Privacy](#privacy).

## Install

**macOS and Linux**

```bash
curl -fsSL https://rsaz.github.io/tokai/install.sh | sh
```

**Windows** (PowerShell)

```powershell
irm https://rsaz.github.io/tokai/install.ps1 | iex
```

The scripts pick the right build for your system. Prefer a file? Download an installer from the [latest release](https://github.com/rsaz/tokai/releases/latest):

| System | Files |
| --- | --- |
| macOS (Apple Silicon and Intel) | `.dmg` |
| Windows (x64) | `-setup.exe` or `.msi` |
| Linux (x64) | `.deb`, `.rpm` or `.AppImage` (the install script unpacks the AppImage, so no FUSE is needed) |

The install scripts live in [`site/`](site/). Read them before you pipe them to a shell; `TOKAI_DRY_RUN=1` prints what they would do without changing anything.

> **Not code-signed yet.** macOS may say the app is from an unidentified developer, and Windows may show a SmartScreen notice the first time. The install scripts avoid the macOS prompt. With a downloaded `.dmg`, right-click Tokai and choose **Open** the first time.

## Features

The **[guide](https://rsaz.github.io/tokai/docs/)** explains every screen, every number and how Tokai gets it. This is the short version.

### The panel

A compact panel at the corner of your screen with one card per tool: every limit on one line (bar, percent, reset time), the plan you are on, banked limit resets and when they expire.

- **Use … now.** With two or more tools, a line above the cards names the one to spend now: it has room on its main limit (weekly, or the plan's monthly pools on Cursor), and among limits resetting within a week the soonest reset comes first. A second line says what to use next ("Next: Codex"), or when a spent tool comes back ("Next: Codex, back in 2h"). The figures are on the cards; hover the line for that limit's figures, a nearly full side limit ("Grok Bot weekly is full, resets in 3h") and an estimate of what would go unused. A full side pool such as Grok Bot weekly never hides the whole tool. Its card is marked **Use now**; click the line for **Analytics → Limits**. Tools at 100% now or failing to refresh are never suggested.
- **Limit reached.** A tool that cannot be used right now (its main limit or a whole-tool limit is spent) says so beside its name, with when usage is available again on your clock when the reset is known: "back at 18:25" later today, "back Fri 18:25" within the week, "back Dec 29" further out. A full side pool never does.
- **Even pace at a glance.** Every limit bar with a known window has a small mark where an even pace would be right now: a fill past it is ahead of pace.
- **Tabs only for what you use.** All, plus one tab per tool you have. With many tools, the unselected tabs shrink to their logo.
- **The version you run** sits beside the name in the header, here and in Analytics.
- **Opens instantly.** It shows the last figures while it refreshes, then updates them. Refresh every 1, 2, 5, 10 or 30 minutes, or on demand; it also reads again a few seconds after any limit resets, and the "resets in" countdowns tick between reads. Hover one and the time on your clock shows at once, just above the row: "Resets in 2d 4h · Fri 18:25".
- **One click to the tool's own page.** The globe on a card or tab opens that tool's usage page in your browser, where you buy credits or use a reset.
- **Your language.** The button in the bottom row switches Tokai between English, Português (Brasil) and Español, the tray menu and alerts included. It starts in English and offers the switch once on a computer set to one of the others; it is also in **Settings → Essentials**.
- **Pin** keeps it above other windows; unpinned, it tucks away when you click elsewhere. On Hyprland, Sway and other desktops where focus follows the mouse, it waits until the pointer has been over it, so crossing another window on the way does not close it. The panel Tokai opens when it starts waits for the pointer on every desktop, so a desktop that finishes starting after Tokai does not hide it before you have seen it.
- **First launch** fills in tool by tool as Tokai finds each one. Tools you do not have never clutter the panel; **Analytics → Sources** shows how to connect them.

<p align="center">
  <img src="docs/screenshots/first-run.png" alt="First launch: each tool shows Checking while Tokai looks for it" width="260">
</p>

### Analytics

Open Analytics from the panel for the bigger picture, from today to the last 24 months, per tool or all together.

Analytics is a normal window: resize it, or use the minimize, maximize and close buttons at its top right. It opens the way you left it: same size, same place, maximized if it was. **Ctrl/Cmd +**, **−** and **0** zoom it (kept for next time), and **F11** toggles full screen. In a narrow window the sidebar folds into a **Sources & views** button. The sidebar and chart legends list the tools you have; tools that are not set up sit at the bottom, muted, and open **Sources** with their setup step. **Share Tokai**, at the foot of the sidebar and on the share button beside the panel's **Open Analytics…**, copies the install link, a short message for a chat, or a prompt that has a coding agent install Tokai: it only copies text, nothing is sent.

<table>
  <tr>
    <td width="50%"><strong>Usage</strong>: tokens by hour or day, by week over 90 days or 12 months, by month over 24; share by tool, top models, when you work, and your live limits.</td>
    <td width="50%"><strong>Live</strong>: burn rate against the sustainable pace (with All Sources picked, a needle per tool on one gauge), a quota chart with a "Now" line and a run-out projection for every weekly limit and each of Cursor's limits (from the meter alone, each in its own color; with Cursor picked, one small chart per reset schedule, the monthly pools together and Grok Bot weekly on its own week; with All Sources picked, Cursor's weekly limit joins the chart and its monthly ones are named under it), and the sessions active in the last 30 minutes. Sessions are flagged when their context is over target (Claude 400k, Codex 300k, OpenCode 128k, Antigravity 256k), they run 12 hours or more, they read 100+ files and logs themselves, get 50+ wakeups, or run 200+ turns per prompt; click a flag to copy a fix prompt. Each session shows its context beside the speed of its newest turn (such as 206K · 48 t/s, end to end, faded once idle 2 minutes), lists its subagents and their models, and can be renamed; its burn share includes the Claude Code subagents it started; <strong>Agent hours</strong> shows when your agents were working and when they were idle, on a 24-hour clock for each of the last 7 days (Claude Code, Codex and OpenCode); a chart shows the most sessions you ran at once each day.</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/analytics.png" alt="Analytics, Usage view"></td>
    <td><img src="docs/screenshots/live.png" alt="Analytics, Live view"></td>
  </tr>
  <tr>
    <td><strong>Limits</strong>: every limit with an even-pace marker, "ahead of pace" warnings and an estimated run-out time. <strong>Left at each reset</strong> shows how much of each limit went unused, reset by reset, from the day you install 1.17.0.</td>
    <td><strong>Models</strong>: every model's requests, input, output, cache writes, cache reads and average tokens per second over the range (Claude Code, Codex and OpenCode; how it is measured: <a href="docs/token-speed.md">token speed</a>).</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/limits.png" alt="Analytics, Limits view"></td>
    <td><img src="docs/screenshots/models.png" alt="Analytics, Models view"></td>
  </tr>
</table>

Estimates are labelled as estimates. Limits come straight from each provider; token counts are measured from the tools' own records.

### Checkup

**Analytics → Checkup** compares your Claude Code `settings.json` and Codex `config.toml` with targets that keep token use down: compact before the context gets huge (at most 400k for Claude, 300k for Codex), at most 3 concurrent subagents nested at most 1 deep, a pinned worker model, low or medium worker reasoning, at most 4 parallel tool calls, and every `MEMORY.md` within the 200 lines Claude Code loads. Each setting that misses has **Copy fix prompt**, a prompt you paste into an agent. A tool that is not signed in and has no recent tokens is left out of the checks, the count and Auto Fix; one line says it is not connected.

Below the settings, **Active sessions** lists the warnings on sessions running now, and **Leaks in the last 30 days** ranks four habits across your past sessions by their share of tokens: compacting late (more than 2% past the target), the session reading files and logs itself, wakeups, and loops that run without a budget.

**Auto Fix** lists every repair that would change a file, all ticked. Untick what you want to keep, then **Back up and apply**: each file is copied to `<file>.tokai-backup` first, an existing lower limit or a pinned model stays, JSON keeps its key order and TOML its comments. Nothing is written until you click, and if one file cannot be written the others are put back.

<p align="center">
  <img src="docs/screenshots/checkup.png" alt="Checkup: each Claude Code and Codex setting against its target, active-session warnings and the 30-day leak ranking" width="560">
</p>

### Tray and menu bar

Where your desktop has a tray (Windows, the macOS menu bar, KDE, XFCE, Cinnamon, Ubuntu, or GNOME with the AppIndicator extension), Tokai lives there:

- Clicking away or the panel's **X** hides it to the tray. The tray menu has **Show Tokai, Refresh now, Open Analytics, Check for updates** (or **Update to X.Y.Z** once one is found), **Start at login** and **Quit**.
- The icon's tooltip (Windows, macOS) has a line per tool with its reset time and what kind of reset it is: "Codex 3% · resets in 3h 30m (5-hour)". On Linux the same figures are the first line of the tray menu. A small dot appears when a limit passes 80%.
- On macOS there is no Dock icon.
- **A ring per tool** (off until you turn it on in **Settings → Tray rings**): each tool gets its own tray icon in place of the Tokai icon. The ring is its weekly limit (monthly on Cursor) colored by how fast it burns: green on an even pace, yellow more than 10 points ahead of it, red at twice the even pace once half is used. Its bar in the panel shows how full the limit is instead, so late in a week a ring on pace can stay green while its bar is red; the ring's card says "on pace". A white notch marks today's even share, and a red **!** shows only while the tool cannot be used. On Windows and macOS, hover a ring for a card with every limit; on Linux the same lines head the ring's menu.

Without a tray (plain GNOME), clicking away minimizes the panel to the dock and the **X** quits.

Rather not have the icon? Turn off **Show Tokai in the tray** (menu bar on macOS) in **Settings → Essentials**. Tokai then behaves as with no tray: clicking away minimizes, the **X** quits, the shortcut still opens it, and on macOS the Dock icon comes back. Turning it on again needs no restart.

### Notifications

Off until you turn them on in **Settings → Notifications**. Then your desktop's own notifications tell you when a limit passes a level you choose (80% by default) or reaches 100%, when a busy window resets, when a limit reset becomes available or is about to expire, and (opt-in) when one session burns a weekly limit at more than twice the pace that lasts to the reset, when Claude or Codex announces a reset for everyone, or when an announced reset is close. Each alert fires once per window, even across restarts.

To get the same alerts on your phone, switch on **ntfy** (a topic in the free ntfy app, or your own server) or **Telegram** (your own bot from @BotFather) under *On your phone*. A send that fails is tried again on the next refreshes, three times in all. The settings file that holds the bot token is readable only by you (mode 0600).

<p align="center">
  <img src="docs/screenshots/settings.png" alt="Settings: the search field and section links, Essentials first, then notifications" width="560">
</p>

### Ask Tokai from an agent (MCP or JSON)

`tokai --mcp` serves two read-only [MCP](https://modelcontextprotocol.io) tools. Your agent starts it as a hidden helper; no window opens and no port is opened.

- `usage_report` (optional `days`, 1–30, default 7): every set-up tool's limits, banked resets and token totals; the weekly limit's pace (the %/h that lasts to the reset, the last hour's and last 24 h's estimated %/h, and when that pace runs it out; `weekly` is null with no weekly limit, a meter at 0% or 100%, or no tokens this week); tokens per model (`cents` is billed spend, Cursor only, null for the others); and live sessions with their estimated %/h.
- `banked_resets`: the limit resets your Claude Code and Codex sign-ins still hold, and when each one expires. It never redeems a reset.

`tokai --json [days]` prints the same `usage_report` once, for scripts and agents without MCP. On Windows, pipe or redirect it (`tokai --json > usage.json`): the app has no console of its own.

```bash
claude mcp add --scope user tokai -- tokai --mcp
```

For Codex, add `[mcp_servers.tokai]` with `command = "tokai"` and `args = ["--mcp"]` to `~/.codex/config.toml`. Use the full path to the app if `tokai` is not on your PATH; the [guide](https://rsaz.github.io/tokai/docs/#mcp) lists it for each system.

### Updates and What's new

When a new version is out, the version beside the **tokai** name turns into an **Update to X.Y.Z** button. One click downloads it, checks its signature against Tokai's key and restarts on the new version: the AppImage is replaced in place, a `.deb` or `.rpm` asks for your password, Windows runs the installer on its own, macOS swaps the app. The tray menu has the same item. Tokai checks GitHub shortly after launch and every 6 hours; turn that off, or check by hand, in **Settings → Updates**.

The first launch after an update opens on **What's new**: the version rolls up to the new one, then a card per feature, the fixes, and the people to thank. Skipped a few releases? It covers every one since the version you had. Click the version beside the name to see it again. Every release's notes are also on the [What's new page](https://rsaz.github.io/tokai/whats-new/).

### Looks

Ten themes (Tokyo Night, Catppuccin Mocha, Dracula, Nord, One Dark, Gruvbox Dark, Rosé Pine, Solarized Dark, GitHub Dark, Editorial) and adjustable translucency, in **Settings**. On [Omarchy](https://omarchy.org), an **Omarchy** theme follows your system theme and repaints on every switch (light Omarchy themes keep Tokai's last dark look).

**Keep text readable** (on by default) raises a translucent window's opacity just enough that text keeps its contrast. On a Linux X11 session it follows the desktop around the panel; on Wayland, macOS and Windows it uses a minimum that reads on any background. Turn it off to use exactly the opacity you set.

**Pin a view:** hover a view in the Analytics sidebar and click its pin: the view moves to the top of the list and Tokai opens on it. One view is pinned at a time. Click the pin again to unpin. **Edit layout** (the tiles icon beside Sync) lets you drag Analytics cards: the others make room, and a card dropped on a view in the sidebar moves there. Escape cancels a drag, **Reset** restores the default. Unpinning goes back to where Tokai opened before, and the panel keeps the tab you left when you come back from Analytics. **Settings → Layout** still picks any start view, panel tabs included, turns the **Use … now** line on or off, and lists every card with its view, place and ↑/↓ order, so cards move from the keyboard too. All of it is saved on this computer.

<p align="center">
  <img src="docs/screenshots/edit-layout.png" alt="Analytics in Edit layout: Live pinned at the top of the sidebar, the bar with Reset and Done, and every card outlined, ready to drag" width="560">
</p>

## Supported tools

| Tool | Limits | Token history |
| --- | --- | --- |
| **Claude Code** | Session, weekly and per-model caps, Extra Credits, API spend, limit resets. Free, Pro, Max, Ultra, Team, Enterprise and API | Claude Code's transcripts on your computer |
| **Codex** | 5-hour and weekly windows, credits, limit resets. Free through Pro, Business and Enterprise | Codex's session logs on your computer |
| **Cursor** | Included pools, on-demand spend, Grok Bot. Free through Ultra, Teams and Enterprise | Your account's usage events |
| **OpenCode** | OpenCode Go's 5-hour, weekly and monthly meters | OpenCode's database on your computer (OpenCode 1 and 2) |
| **Antigravity** | Weekly limits on a Google AI plan, from agy's own `/usage` | Antigravity's conversation files on your computer |

Sign in to a tool and it appears on the next refresh. **Analytics → Sources** shows what Tokai reads for each tool and how to connect the ones it did not find, with each tool's sign-in command (such as `codex login`) ready to copy.

## Privacy

Tokai is built to be safe to leave running:

- **Read-only sign-ins.** It reads the sign-in each tool already saved and never refreshes, rewrites or deletes it, so it can never sign a tool out.
- **Changes settings only when you ask.** Auto Fix is the one feature that writes another tool's file: Claude Code's `settings.json` and Codex's `config.toml`, only after you click **Back up and apply**, and only after copying each file to `<file>.tokai-backup`.
- **Local.** Token history is read from files on your computer. Nothing is uploaded, and there is no Tokai server, account, analytics or telemetry. How many people use Tokai is read only from what GitHub already records (downloads, update checks, stars), on the public [Numbers page](https://rsaz.github.io/tokai/numbers/). The website (not the app) counts visits with GoatCounter, without cookies.
- **Only the tools' own services.** The only network requests go to each tool's own usage service, the same one the tool uses to show you its limits. Two exceptions are opt-in. With the *Reset announced* or *Announced reset soon* alerts on, Tokai reads the public feed at [agentresets.com](https://agentresets.com/api/v1/resets.json) every 5 minutes; that request carries no sign-in and nothing about you. If you switch on ntfy or Telegram, alert texts also go to the server you chose. If you paste a Claude Console Admin key (Settings → Claude Console spend), Tokai reads this month's Console spend from Anthropic's Cost Analytics with it. For its own updates, Tokai reads the public `latest.json` on its GitHub releases (at launch and every 6 hours, unless you turn that off in **Settings → Updates**) and the release notes from GitHub's public API when What's new or the update card shows them; neither request carries anything about you.
- **Its own files** are the last figures and a history index in Tokai's cache folder, which are safe to delete because Tokai rebuilds them, and in its config folder your settings, daily token totals, what each limit had left when it reset and, if you paste one, a Console Admin key (`console-admin-key`, readable only by you; **Remove** in Settings deletes it).
- **Daily totals stay on your computer.** Claude Code deletes its own logs after 30 days, so for the long charts Tokai saves one line per day, tool and model: token and request counts, with no prompts, files or project names. It keeps at most 24 months in `daily-totals.json`, readable only by you. Delete it in **Settings → Your data**; Claude Code days its own logs no longer hold cannot be counted again.
- **So does what each limit had left.** No tool keeps its past limits, so Tokai saves one line per finished limit window in `limit-resets.json`: the tool, the limit, when it reset and the last percent read. 5-hour windows are kept 90 days, longer ones 24 months. The same button deletes it.

Where each sign-in and log is read on Linux, macOS and Windows: [docs/platforms.md](docs/platforms.md).

## Tips and troubleshooting

- **macOS asks to use a Keychain item** on the first read of Claude Code's sign-in. Choose **Always Allow**.
- **A tool does not show up.** Open it once and sign in, then press **Refresh**, or check **Analytics → Sources** for the exact step.
- **Analytics is slow the first time.** Tokai reads the last 30 days of transcripts once (a few seconds for gigabytes of logs), then only what was added since. The first time you pick 90D, 12M or 24M it also reads each tool's older records once, in the background, with its progress under the chart.
- **OpenCode shows "no such table: message", or no tokens after moving to OpenCode 2.** Update Tokai: it reads OpenCode 2's sessions from 1.18.0 on.
- **Undo an Auto Fix.** Copy the `.tokai-backup` file back over the original.
- **No tray icon on GNOME.** Install or enable the AppIndicator extension; Tokai switches to the tray without a restart.
- **A keyboard shortcut** (`Ctrl+Shift+U`) toggles the panel where the desktop allows app shortcuts. On GNOME Wayland, add a custom shortcut in Settings that runs `tokai --toggle`.
- **The panel opens in the middle of the screen, or with borders** (Hyprland and other Wayland setups). Tokai needs XWayland to sit in its corner, and now prefers it even when the session's `GDK_BACKEND` puts Wayland first. Set `TOKAI_GDK_BACKEND` to choose a backend for Tokai alone; on a tiling compositor, a float-and-pin window rule for the class `Tokai` helps. The panel stays inside the screen's free area, below bars such as Waybar (on Hyprland Tokai asks the compositor for that space), and scrolls when the screen is short. The [guide](https://rsaz.github.io/tokai/docs/#linux-desktops) has the details.
- **Start at login** is in **Settings → Essentials** and in the tray menu. With the icon on, Tokai starts quietly in the tray; without one, it opens the panel.

## Uninstall

- **macOS:** turn off Start at login, then drag Tokai from Applications to the Trash.
- **Windows:** Settings → Apps → Installed apps → Tokai → Uninstall.
- **Linux:** remove the `.deb` or `.rpm` with your package manager. For the script's AppImage install, it printed the exact command at the end; it removes `~/.local/share/tokai`, `~/.local/bin/tokai`, Tokai's menu entry and icon, and its Start at login entry (`~/.config/autostart/Tokai.desktop`).

## Platform status

| Platform | Status |
| --- | --- |
| Linux | Verified on GNOME (Wayland session, through XWayland). Hyprland tested in a nested session; other desktops should work |
| macOS | Builds and passes tests in CI; reports from real Macs are welcome |
| Windows | Builds and passes tests in CI; reports from real PCs are welcome |

If Tokai is useful to you, you can [sponsor it on GitHub](https://github.com/sponsors/rsaz) ♥

---

# For contributors

Issues and pull requests are welcome, especially plans that look wrong, new tools, and reports from macOS and Windows. Start with [CONTRIBUTING.md](CONTRIBUTING.md) and [AGENTS.md](AGENTS.md), which holds the architecture and the rules every change keeps.

## Build from source

Requirements: Node.js 20+, Rust (stable), and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/). On Linux also `libdbus-1-dev` (for the system keyring).

```bash
npm install
npm run tauri:dev      # run the app with hot reload
npm run tauri build    # release build for this system
```

On Linux the app runs through XWayland (`GDK_BACKEND=x11,wayland`): Wayland compositors do not let an app place its own window or keep it on top. A session-wide `GDK_BACKEND` that puts Wayland first, such as Hyprland's recommended `wayland,x11,*`, is reordered to put x11 first while XWayland is running; with XWayland turned off the session's value is kept. To choose a backend for Tokai alone, set `TOKAI_GDK_BACKEND`. Under X11, GNOME and KDE the window is also shaped to the panel's rounded corners. Other Wayland compositors (Hyprland, Sway, …) draw an XWayland window's whole rectangle, so there the panel is square and the compositor's own border and rounding apply.

## Project layout

| Path | What lives there |
| --- | --- |
| `src-tauri/src/providers/` | One adapter per tool (limits), `history/` (token history, active sessions), `snapshot.rs` (the data the UI receives) |
| `src-tauri/src/window.rs`, `tray.rs` | Panel placement, show and hide, pin, tray mode |
| `src-tauri/src/alerts.rs` | Notification decisions (pure, tested) and sending |
| `src-tauri/src/checkup/` | Checkup judgements and Auto Fix repairs (the only code that writes another tool's file) |
| `src-tauri/src/mcp.rs` | `tokai --mcp`: the read-only MCP server |
| `src/components/`, `src/features/` | The panel, Analytics, Checkup, Sources and Settings (SolidJS) |
| `src/mocks/` | Sample data for the browser preview |
| `site/` | The download page (with live demos of the app on sample data, `site/demo.js`), the guide (`site/docs/`) and install scripts (GitHub Pages) |

## Preview with sample data

`npm run dev`, then open `http://localhost:5199`. The preview renders the whole UI with sample data, never real accounts. Query options:

- `?view=analytics`, with `&section=live|models|limits` or `&tab=checkup|sources|settings`
- `?mock=core|codex|error|none|usefirst|sidepool|leftover` for other setups (`core` is Claude Code, Codex and Cursor; `usefirst` leaves room on Codex and Antigravity so the **Use … now** line shows; `sidepool` spends Grok Bot weekly and Gemini weekly, as in issues #32 and #34; `leftover` is a Claude Code folder with no sign-in and no tokens, as in issue #185)
- `?firstRun` replays a first launch, tool by tool
- `?update=1` finds a sample update (click the pill beside the version; **Update now** plays a pretend install), `?whatsnew=1` opens What's new as after an update, `?whatsnew=all` as after skipping releases

## Tests

```bash
cd src-tauri
cargo test                       # offline: never touches your accounts
TOKAI_LIVE_TESTS=1 cargo test    # also reads this machine's sign-ins and calls the providers
```

Plus `npm run check` for everything else: typecheck, Biome, Knip (dead code), jscpd (copy-paste), the architecture guard, the frontend unit checks and the build. CI runs it in its `quality` job, and formatting, `clippy -D warnings` and the tests on Linux, macOS and Windows. The platform jobs skip their steps (and say why) when a change touches only docs, the site or Markdown, and when a merge to `main` already passed as that same merge on its pull request (`scripts/ci-plan.mjs`). Any doubt builds.

**Never paste real output into an issue, a pull request or a test fixture:** live runs and logs can contain account names, plan details, session titles and file paths. Use the sample data, or redact.

## Releasing

The version comes from the git tag:

```bash
git tag v1.2.3
git push origin v1.2.3
```

The [Release workflow](.github/workflows/release.yml) writes the version into `package.json`, `Cargo.toml` and `tauri.conf.json`, builds macOS (universal), Linux and Windows into a draft release, and publishes it once every platform has succeeded. A tag with a hyphen (`v1.3.0-rc.1`) becomes a pre-release. Run the workflow by hand (Actions → Release → Run workflow) to build every platform without publishing.

Every installer is signed with the updater key (repository secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`; the public key is in `tauri.conf.json`), and the release carries `latest.json`. Running copies are offered a release as soon as it is published, so write its **What's new in X.Y.Z** right away: the app's What's new and the site's [What's new page](https://rsaz.github.io/tokai/whats-new/) read it from the release.

## Docs

- [The guide](https://rsaz.github.io/tokai/docs/) (source in [`site/docs/`](site/docs/)): how to use every screen and how Tokai works
- [What's new](https://rsaz.github.io/tokai/whats-new/): every release's notes, built from GitHub by `scripts/release-page.mjs`
- [docs/claude-accounts.md](docs/claude-accounts.md): Claude account types, plans, Extra Credits and API
- [docs/codex-accounts.md](docs/codex-accounts.md): Codex plans, windows, credits and limit resets
- [docs/platforms.md](docs/platforms.md): where every sign-in and log is read, per OS
- [DESIGN.md](DESIGN.md): surfaces, layout and chart rules
- [AGENTS.md](AGENTS.md): architecture and rules for contributors and coding agents

---

## Disclaimer

Tokai is an independent project. It is not affiliated with, endorsed by or sponsored by Anthropic, OpenAI, Anysphere (Cursor), Anomaly (OpenCode) or Google. Claude, Codex, ChatGPT, Cursor, OpenCode, Antigravity and Google are trademarks of their owners; their names and marks appear only to identify the tools Tokai reads.

Tokai uses the same usage services the official tools use. They are not public APIs and can change without notice, so a tool may stop showing until Tokai is updated.

## License

[MIT](LICENSE)
