/**
 * A prefilled GitHub issue for a tool Tokai cannot read: the tool, its status,
 * the reason shown, the places its sign-in was looked for, Tokai's version and
 * the system. Home folders are replaced so no user name leaves the computer,
 * and nothing else is sent: the user reads the issue before submitting it.
 * No imports, so the unit check runs it in Node.
 */

export type ReportInput = {
  tool: string;
  status: string;
  note?: string;
  checks?: { place: string; state: string }[];
  version: string;
  os: string;
};

const ISSUES = "https://github.com/rsaz/tokai/issues/new";

const STATE_TEXT: Record<string, string> = {
  used: "used",
  ready: "found, not needed",
  expired: "expired",
  signed_out: "signed out",
  unreadable: "could not be read",
  skipped: "not read (another worked)",
  present: "installed",
  not_found: "not found",
};

/** Words for a check's state. */
export function stateText(state: string): string {
  return STATE_TEXT[state] ?? state.replace(/_/g, " ");
}

/** Removes the user's home folder (and so their name) from a path in text. */
export function scrubPaths(text: string): string {
  return text
    .replace(/[A-Za-z]:\\Users\\[^\\\s"']+/g, "%USERPROFILE%")
    .replace(/\/(?:home|Users)\/[^/\s"']+/g, "~")
    .replace(/\\\\wsl(?:\$|\.localhost)\\([^\\\s]+)\\home\\[^\\\s"']+/g, "\\\\wsl$\\$1\\home\\~");
}

/** The issue page, title and body filled in. Never contains whitespace. */
export function reportUrl(input: ReportInput): string {
  const lines = [
    `**Tool:** ${input.tool}`,
    `**Status:** ${input.status}`,
    `**Tokai:** ${input.version} on ${input.os}`,
    "",
    "**What Tokai said:**",
    `> ${scrubPaths(input.note?.trim() || "(no message)")}`,
    "",
  ];
  if (input.checks?.length) {
    lines.push("**Where Tokai looked:**");
    for (const check of input.checks) lines.push(`- ${scrubPaths(check.place)}: ${stateText(check.state)}`);
    lines.push("");
  }
  lines.push("**What I expected:**", "", "<!-- e.g. I use the desktop app / the CLI / both, and signed in with … -->");
  const title = `${input.tool}: ${input.status.toLowerCase()} on ${input.os}`;
  const query = `title=${encodeURIComponent(title)}&body=${encodeURIComponent(lines.join("\n"))}&labels=sign-in`;
  return `${ISSUES}?${query}`;
}

/** The system, in the words an issue needs. */
export function osName(userAgent: string): string {
  if (/Mac/i.test(userAgent)) return "macOS";
  if (/Win/i.test(userAgent)) return "Windows";
  return "Linux";
}
