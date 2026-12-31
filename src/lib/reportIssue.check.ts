/**
 * Self-check for reportIssue. Run: `node src/lib/reportIssue.check.ts` (Node 22.18+).
 */
import { osName, reportUrl, scrubPaths, stateText } from "./reportIssue.ts";

const failures: string[] = [];
const assert = (ok: unknown, msg: string) => void (ok || failures.push(msg));
const same = (got: string, want: string) => assert(got === want, `got ${got}, want ${want}`);

// Home folders (and so user names) never leave the computer.
same(scrubPaths("read C:\\Users\\jane\\.codex\\auth.json: denied"), "read %USERPROFILE%\\.codex\\auth.json: denied");
same(scrubPaths("missing /home/jane/.claude/.credentials.json"), "missing ~/.claude/.credentials.json");
same(scrubPaths("/Users/jane/Library/x"), "~/Library/x");
same(scrubPaths("\\\\wsl$\\Ubuntu\\home\\jane\\.codex"), "\\\\wsl$\\Ubuntu\\home\\~\\.codex");

// The link opens GitHub's new issue page, with no whitespace (update::openable).
{
  const url = reportUrl({
    tool: "Cursor",
    status: "Needs attention",
    note: "Cursor's sign-in has expired. Open Cursor once.\n/home/jane/x",
    checks: [
      { place: "Cursor IDE", state: "expired" },
      { place: "Cursor CLI", state: "not_found" },
    ],
    version: "1.9.0",
    os: "Linux",
  });
  assert(url.startsWith("https://github.com/rsaz/tokai/issues/new?title="), `opens ${url}`);
  assert(!/\s/.test(url), "no whitespace in the link");
  const params = new URL(url).searchParams;
  const body = params.get("body") ?? "";
  assert(body.includes("- Cursor IDE: expired"), "lists the IDE check");
  assert(body.includes("- Cursor CLI: not found"), "lists the CLI check");
  assert(body.includes("1.9.0 on Linux"), "names version and system");
  assert(!body.includes("jane"), "no user name");
  same(params.get("title") ?? "", "Cursor: needs attention on Linux");
}

// States and systems read as words.
same(stateText("signed_out"), "signed out");
same(stateText("something_new"), "something new");
same(osName("Mozilla/5.0 (Windows NT 10.0; Win64; x64)"), "Windows");
same(osName("Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)"), "macOS");
same(osName("Mozilla/5.0 (X11; Linux x86_64)"), "Linux");

if (failures.length) throw new Error(`reportIssue checks failed:\n${failures.join("\n")}`);
console.log("reportIssue checks passed");
