import type { ClaudeFolderRow } from "../lib/claudeFolders";

/** Browser preview: two made-up Claude Code folders and one hidden. */
export function sampleClaudeFolders(): ClaudeFolderRow[] {
  const row = (path: string, label: string, extra: Partial<ClaudeFolderRow> = {}): ClaudeFolderRow => ({
    path,
    label,
    name: "",
    hidden: false,
    added: false,
    isDefault: false,
    sameAs: null,
    ...extra,
  });
  return [
    row("~/.claude", "default", { isDefault: true }),
    row("~/.claude-work", "Acme", { name: "Acme" }),
    row("~/.claude-old", "old", { hidden: true }),
  ];
}
