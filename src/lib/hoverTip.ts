/** Gap between the hovered row and the tip, and the least room kept to the window's edge. */
const GAP = 6;
const EDGE = 6;

type Box = { top: number; bottom: number };
type Size = { width: number; height: number };
type Viewport = { width: number; height: number };

/**
 * Where Tokai's own hover tip goes (issue 165): above the hovered row, centered on the
 * pointer, so it never sits under the pointer the way a system tooltip can. Below the row
 * only when the window has no room above it. Always inside the window.
 */
export function placeTip(row: Box, tip: Size, pointerX: number, view: Viewport): { left: number; top: number } {
  const maxLeft = Math.max(EDGE, view.width - tip.width - EDGE);
  const left = Math.min(Math.max(EDGE, pointerX - tip.width / 2), maxLeft);
  const above = row.top - GAP - tip.height;
  if (above >= EDGE) return { left, top: above };
  const below = row.bottom + GAP;
  return { left, top: Math.max(EDGE, Math.min(below, view.height - tip.height - EDGE)) };
}
