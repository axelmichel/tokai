/**
 * When the pointer counts as having been over the panel (#95): it moved while over it. A window
 * that appears under a pointer standing still gets a pointer move at that spot from WebKit, and
 * that alone is no visit. AppImageHub's test leaves the pointer in the middle of the screen,
 * where the panel opens, so the panel folded before its screenshot.
 */
export interface VisitTracker {
  /** A pointer move at screen point (x, y): true once the pointer has moved since it came in. */
  move(x: number, y: number): boolean;
  /** The pointer left, or the window lost focus: the next move starts again. */
  reset(): void;
}

export function createVisitTracker(): VisitTracker {
  let anchor: { x: number; y: number } | null = null;
  return {
    move(x, y) {
      if (!anchor) {
        anchor = { x, y };
        return false;
      }
      return x !== anchor.x || y !== anchor.y;
    },
    reset() {
      anchor = null;
    },
  };
}
