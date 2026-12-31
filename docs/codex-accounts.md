# Codex accounts, plans, and limits

How Tokai reads Codex usage and what the Codex tab shows for each account shape.

## Account type first, then the option

Codex signs in with ChatGPT, so the account type comes from the ChatGPT plan (`plan_type`).

| ChatGPT plan | Account type | Option badge |
| --- | --- | --- |
| `free`, `go`, `plus` | Personal | Free, Go, Plus |
| `prolite`, `pro`, `promax` | Personal | Pro 100, Pro 200, Pro 500 |
| `team`, `business`, `sci` | Team | none (badge reads `Team`) |
| `self_serve_business_prolite`, `sci_plus` | Team | Premium |
| `self_serve_business_usage_based` | Team | Usage-based |
| `enterprise`, `ent26` | Enterprise | none |
| `enterprise_cbp_*` | Enterprise | Usage-based |
| `edu`, `edu_plus`, `edu_pro` | Enterprise | Edu, Edu Plus, Edu Pro |
| API key login (`auth_mode: apikey`) | API | none (purple `API` badge) |

An OpenAI API key stored beside a ChatGPT sign-in (`OPENAI_API_KEY` in `auth.json`) adds a separate **API** badge and an **API** row. Its spend is never mixed into the plan windows.

## What the tab shows

| Row | Source field | Notes |
| --- | --- | --- |
| **5-hour limit** | `rate_limit.primary_window` | Label comes from the window length, not a fixed name |
| **Weekly limit** | `rate_limit.secondary_window` | |
| **Code review** | `code_review_rate_limit` | Only when the plan has one |
| **<Model> · <window>** | `additional_rate_limits[]` | Per-model or per-feature caps |
| **Credit limit** | `spend_control.individual_limit` | A credit cap the workspace sets on the member: `300 / 1000 credits`, with its reset |
| **Credits** | `credits` | A balance, never a bar: `125 credits · $5.00` (ChatGPT sells credits at 4¢) |
| **Limit resets** | `rate_limit_reset_credits.available_count` | Dashboard "Usage limit resets": `2 · expires in 5d 2h`. Hidden at 0 |

The reset expiry comes from a second endpoint, `GET wham/rate-limit-reset-credits` (with the Codex desktop headers `OpenAI-Beta: codex-1`, `originator: Codex Desktop`). Tokai reads it at most hourly, or as soon as the count changes, and only trusts it when its count matches the usage payload's.
| **API** | `OPENAI_API_KEY` beside a plan | Informational |

These match the OpenAI usage dashboard ("Plan limits"), which shows the same windows as percent left. Tokai shows percent used. The dashboard notes the limits are shared across Codex, Work, Workspace Agents, and ChatGPT for Excel, so the tab measures that shared pool, not Codex alone.

The ring shows the fuller of the 5-hour and weekly windows. On a tie it shows the 5-hour window, which resets first. The other windows stay as rows with their own reset time.

Credits and Limit resets are counts with no cap. The quick panel shows them as a label and value with no bar. Analytics will chart them later.

A plan with no windows yet (common on Free before the first turn) shows a note instead of 0% bars.

## Where usage comes from

Preferred, the same endpoint Codex's `/status` reads:

```text
GET https://chatgpt.com/backend-api/wham/usage
Authorization: Bearer <tokens.access_token from ~/.codex/auth.json>
ChatGPT-Account-Id: <tokens.account_id>
```

Fallback: the newest `rate_limits` snapshot Codex writes into `~/.codex/sessions/**/rollout-*.jsonl` (`event_msg` / `token_count` lines). Tokai reads only the tail of the newest files.

- Windows whose reset time already passed are hidden, not shown with last period's percent
- Confidence is Medium for a fresh snapshot, Low once it is older than 15 minutes or a window was hidden

`CODEX_HOME` is honored when set. Otherwise the folder is `~/.codex` (`%USERPROFILE%\.codex` on Windows). The Codex CLI, its IDE extension and the Codex app all share this folder.

**Codex inside WSL (Windows).** Codex run inside a WSL distro keeps its own `~/.codex` there. When `CODEX_HOME` is unset and Windows has no Codex sign-in (no `%USERPROFILE%\.codex\auth.json` and no `Codex Auth` entry in Credential Manager), Tokai looks in running distros (`\\wsl$\<distro>\home\<user>\.codex`) and reads the first signed-in one, history included. A stopped distro is never started: start WSL (open its terminal) and Tokai finds it on the next refresh.

**Omarchy accounts.** Omarchy can hold several Codex sign-ins and switch between them (`omarchy agent account use codex <account>`). Each added account keeps its `auth.json` in `~/.local/state/omarchy/agents/accounts/codex/<id>/` (under `$XDG_STATE_HOME` when set), and Codex runs with `CODEX_HOME` pointing there. When Omarchy's account list (`accounts/codex.json`) names an added account as active, Tokai reads the sign-in from that account's folder, so the Codex tab shows the account your sessions use. The list is only read. Token history is unchanged: Omarchy links each account's `sessions/` back to `~/.codex`. Tokai shows the active account only, not every account at once.

### Keyring sign-ins

With `cli_auth_credentials_store = "keyring"` (or `"auto"` where a keyring works) in `config.toml`, Codex keeps the same JSON in the OS credential store instead of `auth.json`. When there is no `auth.json`, Tokai reads that entry (read-only):

- Service `Codex Auth`, account `cli|` + the first 16 hex digits of SHA-256 over the canonical Codex folder path (Codex's own `compute_store_key`)
- macOS Keychain (asks once; choose **Always Allow**), Windows Credential Manager, Linux Secret Service
- Codex's separate encrypted "secrets" backend is not read

## Tokens

Tokai never refreshes or rewrites Codex's tokens. OpenAI refresh tokens are single use: rotating one from Tokai would sign Codex out. When the access token has expired, Tokai falls back to the session snapshot and asks you to open Codex once, which refreshes the sign-in.
