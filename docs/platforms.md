# Where Tokai finds each sign-in

Tokai does not sign in to anything itself. It reads the sign-in each tool already saved on the machine, read-only, and asks that tool's own usage endpoint. If you use the tool, Tokai finds it.

| | Linux | macOS | Windows |
| --- | --- | --- | --- |
| **Claude Code** | `~/.claude/.credentials.json` (`CLAUDE_CONFIG_DIR` first, else `~/.config/claude`) | Keychain item `Claude Code-credentials` (asks once) | `%USERPROFILE%\.claude\.credentials.json` |
| Claude app (desktop) | `~/.config/Claude/config.json` (community builds), encrypted, key from the Secret Service | `~/Library/Application Support/Claude/config.json`, encrypted, key from Keychain `Claude Safe Storage` (asks once) | `%LOCALAPPDATA%\Claude-Data\claude_*\config.json` (Microsoft Store build) or `%APPDATA%\Claude\config.json`, encrypted, key from `Local State` (DPAPI) |
| Claude plan / API hints | `~/.claude.json` (or `$CLAUDE_CONFIG_DIR/.claude.json`) | same | `%USERPROFILE%\.claude.json` |
| **Codex** | `~/.codex/auth.json` | `~/.codex/auth.json` | `%USERPROFILE%\.codex\auth.json` |
| Codex in keyring mode | Secret Service `Codex Auth` | Keychain `Codex Auth` (asks once) | Credential Manager `Codex Auth` |
| Codex inside WSL | none | none | `\\wsl$\<distro>\home\<user>\.codex\auth.json`, running distros only, when Windows has no Codex sign-in (no `auth.json`, no Credential Manager entry) |
| Codex fallback | `~/.codex/sessions/**/rollout-*.jsonl` | same | same |
| **Cursor** (IDE) | `~/.config/Cursor/User/globalStorage/state.vscdb` | `~/Library/Application Support/Cursor/User/globalStorage/state.vscdb` | `%APPDATA%\Cursor\User\globalStorage\state.vscdb` |
| Cursor CLI (`agent`) | `~/.config/cursor/auth.json` (`XDG_CONFIG_HOME`), its tokens there or in Secret Service `cursor-credentials` / `cursor-user` | Keychain `cursor-access-token` / `cursor-user` (asks once), or `~/.cursor/auth.json` | `%APPDATA%\Cursor\auth.json`, its tokens there or in `auth.dpapi` beside it (DPAPI) |
| Cursor CLI on the Grok host | `~/.grok/auth.json` (`cursor::session`) | same | `%USERPROFILE%\.grok\auth.json` |
| **OpenCode** (Go meters) | `~/.local/share/opencode/auth.json` (`opencode-go` key), or `OPENCODE_API_KEY` | same | `%USERPROFILE%\.local\share\opencode\auth.json` |
| **Antigravity** (agy meters) | none: runs `agy -p /usage` (agy's own sign-in; `agy` on `PATH`, else `~/.local/bin/agy`) | same, plus `/opt/homebrew/bin/agy`, `/usr/local/bin/agy` | same; else `%LOCALAPPDATA%\agy\bin\agy.exe`, where its installer puts it (not on `PATH`) |
| Claude Code token history | `~/.claude/projects/**/*.jsonl` (also `~/.config/claude/projects`, `CLAUDE_CONFIG_DIR`) | same | `%USERPROFILE%\.claude\projects` |
| Codex token history | `~/.codex/sessions/**/*.jsonl` | same | `%USERPROFILE%\.codex\sessions` |
| Cursor token history | usage events from cursor.com (signed-in session) | same | same |
| OpenCode token history | `~/.local/share/opencode/opencode.db` (SQLite, read-only; OpenCode 1's tables and OpenCode 2's) | same | `%USERPROFILE%\.local\share\opencode\opencode.db` |
| Antigravity token history | `~/.gemini/antigravity-cli/conversations/*.db` (SQLite, read-only), also `antigravity-acp` and `antigravity-ide` | same | `%USERPROFILE%\.gemini\antigravity-cli\conversations` (and the same two) |
| Claude Code settings (Checkup reads, Auto Fix writes) | `~/.claude/settings.json` (else `~/.config/claude/settings.json`, or `CLAUDE_CONFIG_DIR`) | same | `%USERPROFILE%\.claude\settings.json` |
| Claude Code memory indexes (Checkup) | `~/.claude/projects/*/memory/MEMORY.md` | same | `%USERPROFILE%\.claude\projects\*\memory\MEMORY.md` |
| Codex settings (Checkup reads, Auto Fix writes) | `~/.codex/config.toml` | same | `%USERPROFILE%\.codex\config.toml` |
| Omarchy theme (Settings → Theme → Omarchy) | `~/.local/state/omarchy/current/theme/colors.toml` and `current/theme.name` (watched, read-only) | none | none |
| Tokai's own cache | `~/.cache/tokai` | `~/Library/Caches/tokai` | `%LOCALAPPDATA%\tokai` |
| Tokai's settings, daily totals (`daily-totals.json`) and past limit resets (`limit-resets.json`) | `~/.config/tokai` | `~/Library/Application Support/tokai` | `%APPDATA%\tokai` |

`CODEX_HOME` overrides the Codex folder on every OS. On Omarchy, when another Codex account is active, Tokai reads Codex's sign-in from that account's folder (`~/.local/state/omarchy/agents/accounts/codex/<id>/auth.json`; see [codex-accounts.md](codex-accounts.md)). `OPENCODE_DATA_DIR` overrides OpenCode's data folder (else `XDG_DATA_HOME/opencode`), and `AGY_HOME` overrides `~/.gemini/antigravity-cli`, and `GROK_HOME` overrides `~/.grok`.

## What a user has to do

- **Linux, Windows:** nothing. Sign in to the tools you use; Tokai picks them up on the next refresh.
- **macOS:** the same, plus one prompt the first time Tokai reads a Keychain item (Claude Code always; the Claude app's `Claude Safe Storage` only when Claude Code has no working sign-in; Codex only in keyring mode; Cursor when its sign-in is encrypted, and the Cursor CLI when no other Cursor sign-in works). Choose **Always Allow** so it does not ask on every refresh.

## Rules

- **Read-only.** Tokai never refreshes, rewrites, or deletes another tool's credentials, so it can never sign that tool out. When a token has expired, Tokai shows the last figures with their age ("as of 3h ago") and asks you to open the tool once.
- **Settings change only on a click.** Checkup reads Claude Code's `settings.json` and Codex's `config.toml`. Auto Fix is the only code that writes them, and only after you press **Back up and apply**: each file is first copied beside itself as `<file>.tokai-backup` (`.1`, `.2`, … when that name is taken). Sign-in files are never touched.
- **No extra installs.** Cursor's, OpenCode's and Antigravity's databases are read with the SQLite built into Tokai; no `sqlite3` command is needed. A database with nothing waiting in its write-ahead log opens `immutable`, so Tokai creates no `-wal` or `-shm` file in the other tool's folder.
- **Cursor's encrypted sign-in.** Newer Cursor builds store the token encrypted (`cursor-safe-storage:v1:…` in `state.vscdb`); Tokai decrypts it in memory and writes nothing back.
  - **Windows:** with the key in `%APPDATA%\Cursor\Local State`, which Windows unprotects only for the signed-in user (DPAPI).
  - **Linux** (Cursor 3.34 and later): with Cursor's "Safe Storage" password from your keyring (GNOME Keyring, KWallet: the Secret Service entry `chrome_libsecret_os_crypt_password_v2` for `application` `cursor`). A locked keyring is skipped, never unlocked; Tokai says so. Without a keyring Cursor uses Chromium's fixed password, which Tokai also reads.
  - **macOS:** with Cursor's "Safe Storage" password from the Keychain (`Cursor Safe Storage`, account `Cursor`; macOS asks once).
- **Cursor without the IDE.** The Cursor CLI (`agent`, `cursor-agent`) keeps its own sign-in, and after Cursor switches it to the Grok host, so does Grok (`~/.grok/auth.json`). Tokai reads all three places. A working IDE sign-in always comes first, so with both the IDE and the CLI installed Tokai shows the IDE's account, even when the CLI is signed in to a different one. The CLI's and Grok's sign-ins are the fallback, freshest first: used when the IDE has no working token (uninstalled, signed out, expired) or Cursor refuses it, so an old IDE sign-in left on disk does not hide a CLI that works. The CLI's secret store (the Keychain on macOS) is read only when no file gave a working token. When every sign-in has expired, Tokai says what renews it: open Cursor, or run `agent`. The Windows PasswordVault (the CLI's opt-in `CURSOR_CLI_WINDOWS_CREDENTIAL_MANAGER=1`) is not read.
- **Cursor teams.** A member of more than one team sees the team Cursor has active (the one its team switcher last chose, read from `state.vscdb`, read-only); Tokai asks Cursor for that team's figures and names it in the Team row. A CLI sign-in uses that team only when it is the same account as the IDE's. Analytics' Cursor token history covers every team.
- **Claude without Claude Code.** The Claude desktop app keeps its own sign-in, not shared with Claude Code (`oauth:tokenCacheV2` in its `config.json`, encrypted with Electron's safeStorage like Cursor's). Claude Code's sign-in comes first while it works; the app's is the fallback, its entry with the `user:profile` scope (the usage endpoint refuses an inference-only token). Tokai never uses its refresh token. When it has expired the message says to open the Claude app.
- **Codex in WSL** (Windows): Codex inside WSL keeps its own `~/.codex` there. When `CODEX_HOME` is unset and Windows has no Codex sign-in (neither `auth.json` nor a Credential Manager entry), Tokai lists running distros (`wsl.exe --list --running`, at most every 5 minutes) and reads the first one with a signed-in Codex. It never starts a distro: opening `\\wsl# Where Tokai finds each sign-in

Tokai does not sign in to anything itself. It reads the sign-in each tool already saved on the machine, read-only, and asks that tool's own usage endpoint. If you use the tool, Tokai finds it.

| | Linux | macOS | Windows |
| --- | --- | --- | --- |
| **Claude Code** | `~/.claude/.credentials.json` (`CLAUDE_CONFIG_DIR` first, else `~/.config/claude`) | Keychain item `Claude Code-credentials` (asks once) | `%USERPROFILE%\.claude\.credentials.json` |
| Claude app (desktop) | `~/.config/Claude/config.json` (community builds), encrypted, key from the Secret Service | `~/Library/Application Support/Claude/config.json`, encrypted, key from Keychain `Claude Safe Storage` (asks once) | `%LOCALAPPDATA%\Claude-Data\claude_*\config.json` (Microsoft Store build) or `%APPDATA%\Claude\config.json`, encrypted, key from `Local State` (DPAPI) |
| Claude plan / API hints | `~/.claude.json` (or `$CLAUDE_CONFIG_DIR/.claude.json`) | same | `%USERPROFILE%\.claude.json` |
| **Codex** | `~/.codex/auth.json` | `~/.codex/auth.json` | `%USERPROFILE%\.codex\auth.json` |
| Codex in keyring mode | Secret Service `Codex Auth` | Keychain `Codex Auth` (asks once) | Credential Manager `Codex Auth` |
| Codex inside WSL | none | none | `\\wsl$\<distro>\home\<user>\.codex\auth.json`, running distros only, when `%USERPROFILE%\.codex` has no sign-in |
| Codex fallback | `~/.codex/sessions/**/rollout-*.jsonl` | same | same |
| **Cursor** (IDE) | `~/.config/Cursor/User/globalStorage/state.vscdb` | `~/Library/Application Support/Cursor/User/globalStorage/state.vscdb` | `%APPDATA%\Cursor\User\globalStorage\state.vscdb` |
| Cursor CLI (`agent`) | `~/.config/cursor/auth.json` (`XDG_CONFIG_HOME`), its tokens there or in Secret Service `cursor-credentials` / `cursor-user` | Keychain `cursor-access-token` / `cursor-user` (asks once), or `~/.cursor/auth.json` | `%APPDATA%\Cursor\auth.json`, its tokens there or in `auth.dpapi` beside it (DPAPI) |
| Cursor CLI on the Grok host | `~/.grok/auth.json` (`cursor::session`) | same | `%USERPROFILE%\.grok\auth.json` |
| **OpenCode** (Go meters) | `~/.local/share/opencode/auth.json` (`opencode-go` key), or `OPENCODE_API_KEY` | same | `%USERPROFILE%\.local\share\opencode\auth.json` |
| **Antigravity** (agy meters) | none: runs `agy -p /usage` (agy's own sign-in; `agy` on `PATH`, else `~/.local/bin/agy`) | same, plus `/opt/homebrew/bin/agy`, `/usr/local/bin/agy` | same; else `%LOCALAPPDATA%\agy\bin\agy.exe`, where its installer puts it (not on `PATH`) |
| Claude Code token history | `~/.claude/projects/**/*.jsonl` (also `~/.config/claude/projects`, `CLAUDE_CONFIG_DIR`) | same | `%USERPROFILE%\.claude\projects` |
| Codex token history | `~/.codex/sessions/**/*.jsonl` | same | `%USERPROFILE%\.codex\sessions` |
| Cursor token history | usage events from cursor.com (signed-in session) | same | same |
| OpenCode token history | `~/.local/share/opencode/opencode.db` (SQLite, read-only; OpenCode 1's tables and OpenCode 2's) | same | `%USERPROFILE%\.local\share\opencode\opencode.db` |
| Antigravity token history | `~/.gemini/antigravity-cli/conversations/*.db` (SQLite, read-only), also `antigravity-acp` and `antigravity-ide` | same | `%USERPROFILE%\.gemini\antigravity-cli\conversations` (and the same two) |
| Claude Code settings (Checkup reads, Auto Fix writes) | `~/.claude/settings.json` (else `~/.config/claude/settings.json`, or `CLAUDE_CONFIG_DIR`) | same | `%USERPROFILE%\.claude\settings.json` |
| Claude Code memory indexes (Checkup) | `~/.claude/projects/*/memory/MEMORY.md` | same | `%USERPROFILE%\.claude\projects\*\memory\MEMORY.md` |
| Codex settings (Checkup reads, Auto Fix writes) | `~/.codex/config.toml` | same | `%USERPROFILE%\.codex\config.toml` |
| Omarchy theme (Settings → Theme → Omarchy) | `~/.local/state/omarchy/current/theme/colors.toml` and `current/theme.name` (watched, read-only) | none | none |
| Tokai's own cache | `~/.cache/tokai` | `~/Library/Caches/tokai` | `%LOCALAPPDATA%\tokai` |
| Tokai's settings, daily totals (`daily-totals.json`) and past limit resets (`limit-resets.json`) | `~/.config/tokai` | `~/Library/Application Support/tokai` | `%APPDATA%\tokai` |

`CODEX_HOME` overrides the Codex folder on every OS. On Omarchy, when another Codex account is active, Tokai reads Codex's sign-in from that account's folder (`~/.local/state/omarchy/agents/accounts/codex/<id>/auth.json`; see [codex-accounts.md](codex-accounts.md)). `OPENCODE_DATA_DIR` overrides OpenCode's data folder (else `XDG_DATA_HOME/opencode`), and `AGY_HOME` overrides `~/.gemini/antigravity-cli`, and `GROK_HOME` overrides `~/.grok`.

## What a user has to do

- **Linux, Windows:** nothing. Sign in to the tools you use; Tokai picks them up on the next refresh.
- **macOS:** the same, plus one prompt the first time Tokai reads a Keychain item (Claude Code always; the Claude app's `Claude Safe Storage` only when Claude Code has no working sign-in; Codex only in keyring mode; Cursor when its sign-in is encrypted, and the Cursor CLI when no other Cursor sign-in works). Choose **Always Allow** so it does not ask on every refresh.

## Rules

- **Read-only.** Tokai never refreshes, rewrites, or deletes another tool's credentials, so it can never sign that tool out. When a token has expired, Tokai shows the last figures with their age ("as of 3h ago") and asks you to open the tool once.
- **Settings change only on a click.** Checkup reads Claude Code's `settings.json` and Codex's `config.toml`. Auto Fix is the only code that writes them, and only after you press **Back up and apply**: each file is first copied beside itself as `<file>.tokai-backup` (`.1`, `.2`, … when that name is taken). Sign-in files are never touched.
- **No extra installs.** Cursor's, OpenCode's and Antigravity's databases are read with the SQLite built into Tokai; no `sqlite3` command is needed. A database with nothing waiting in its write-ahead log opens `immutable`, so Tokai creates no `-wal` or `-shm` file in the other tool's folder.
- **Cursor's encrypted sign-in.** Newer Cursor builds store the token encrypted (`cursor-safe-storage:v1:…` in `state.vscdb`); Tokai decrypts it in memory and writes nothing back.
  - **Windows:** with the key in `%APPDATA%\Cursor\Local State`, which Windows unprotects only for the signed-in user (DPAPI).
  - **Linux** (Cursor 3.34 and later): with Cursor's "Safe Storage" password from your keyring (GNOME Keyring, KWallet: the Secret Service entry `chrome_libsecret_os_crypt_password_v2` for `application` `cursor`). A locked keyring is skipped, never unlocked; Tokai says so. Without a keyring Cursor uses Chromium's fixed password, which Tokai also reads.
  - **macOS:** with Cursor's "Safe Storage" password from the Keychain (`Cursor Safe Storage`, account `Cursor`; macOS asks once).
- **Cursor without the IDE.** The Cursor CLI (`agent`, `cursor-agent`) keeps its own sign-in, and after Cursor switches it to the Grok host, so does Grok (`~/.grok/auth.json`). Tokai reads all three places. A working IDE sign-in always comes first, so with both the IDE and the CLI installed Tokai shows the IDE's account, even when the CLI is signed in to a different one. The CLI's and Grok's sign-ins are the fallback, freshest first: used when the IDE has no working token (uninstalled, signed out, expired) or Cursor refuses it, so an old IDE sign-in left on disk does not hide a CLI that works. The CLI's secret store (the Keychain on macOS) is read only when no file gave a working token. When every sign-in has expired, Tokai says what renews it: open Cursor, or run `agent`. The Windows PasswordVault (the CLI's opt-in `CURSOR_CLI_WINDOWS_CREDENTIAL_MANAGER=1`) is not read.
- **Cursor teams.** A member of more than one team sees the team Cursor has active (the one its team switcher last chose, read from `state.vscdb`, read-only); Tokai asks Cursor for that team's figures and names it in the Team row. A CLI sign-in uses that team only when it is the same account as the IDE's. Analytics' Cursor token history covers every team.
 would, so a stopped one is not looked at, and the setup step says to start WSL.
- **Where Tokai looked.** Each read records the places it checked per tool and what it found (used, expired, signed out, not found, …). Analytics → Sources lists them under a tool that is not connected or needs attention, with **Report this problem**: a prefilled GitHub issue (message, places, Tokai's version and system; home folders replaced, nothing sent until you submit it).
- **Antigravity limits** need the `agy` command: Tokai runs `agy -p /usage` (45 s limit, at most once every 5 minutes). Without agy installed the tab shows its setup step (the Antigravity app or IDE alone shares agy's sign-in but has no `/usage`, so the step says to install agy); history still reads from the conversation files.
- A tool that is not installed or not signed in shows as **Not connected** with its setup step, never as an error.

## Verified

Linux is verified end to end. The macOS and Windows paths follow each tool's documented locations and Codex's open-source storage code; they compile on every platform but have not yet been run on a Mac or Windows machine.
