/**
 * Self-check for dragging cards in layout edit mode, against a small fake DOM
 * (fixed boxes, elementFromPoint, closest, window events). Run:
 * `node --import tsx src/features/analytics/cardDrag.check.ts`.
 */
import { type CardId, defaultLayout, type Layout } from "../../lib/layout.ts";
import { startCardDrag } from "./cardDrag.ts";

const failures: string[] = [];
const assert = (ok: unknown, msg: string) => void (ok || failures.push(msg));

// ---- A fake page: the Live view board and the sidebar ----------------------

type Box = { x: number; y: number; w: number; h: number };
class FakeElement {
  dataset: Record<string, string>;
  classes = new Set<string>();
  classList = {
    add: (c: string) => void this.classes.add(c),
    remove: (c: string) => void this.classes.delete(c),
    contains: (c: string) => this.classes.has(c),
  };
  style: Record<string, string> = {};
  isConnected = true;
  constructor(
    public box: Box,
    data: Record<string, string>,
    public parent: FakeElement | null = null,
    cls = "",
  ) {
    this.dataset = data;
    if (cls) this.classes.add(cls);
  }
  getBoundingClientRect() {
    const { x, y, w, h } = this.box;
    return { left: x, top: y, x, y, width: w, height: h, right: x + w, bottom: y + h };
  }
  /** Only the selectors cardDrag.ts uses. */
  closest(selector: string): FakeElement | null {
    const attr = selector.match(/^\[data-(\w+)\]$/)?.[1];
    const cls = selector.match(/^\.([\w-]+)$/)?.[1];
    for (let el: FakeElement | null = this; el; el = el.parent) {
      if (attr && attr in el.dataset) return el;
      if (cls && el.classes.has(cls)) return el;
    }
    return null;
  }
}

const inside = (b: Box, x: number, y: number) => x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h;
const main = new FakeElement({ x: 220, y: 0, w: 900, h: 800 }, {}, null, "analytics__main");
const board = new FakeElement({ x: 240, y: 100, w: 860, h: 700 }, { board: "live" }, main);
const lane = (id: string, box: Box) => new FakeElement(box, { lane: id }, board);
const lanes = {
  top: lane("top", { x: 240, y: 100, w: 860, h: 60 }),
  left: lane("left", { x: 240, y: 170, w: 500, h: 300 }),
  right: lane("right", { x: 750, y: 170, w: 350, h: 300 }),
  bottom: lane("bottom", { x: 240, y: 480, w: 860, h: 300 }),
};
const card = (id: CardId, parent: FakeElement, box: Box) => new FakeElement(box, { card: id }, parent);
const cards = {
  "weekly-quota": card("weekly-quota", lanes.left, { x: 240, y: 170, w: 500, h: 300 }),
  burn: card("burn", lanes.right, { x: 750, y: 170, w: 350, h: 300 }),
  "active-agents": card("active-agents", lanes.bottom, { x: 240, y: 480, w: 860, h: 140 }),
  "agent-peaks": card("agent-peaks", lanes.bottom, { x: 240, y: 630, w: 860, h: 140 }),
};
const usageView = new FakeElement({ x: 10, y: 380, w: 200, h: 36 }, { view: "usage" });
// Topmost first, as elementFromPoint sees them.
const hitOrder: FakeElement[] = [...Object.values(cards), ...Object.values(lanes), usageView, board, main];

// window, as the browser runs it for an event on the page: capture listeners
// first, then the others, unless a capture listener stops the event.
const phases = { capture: new EventTarget(), bubble: new EventTarget() };
const isCapture = (o: unknown) =>
  o === true || (typeof o === "object" && o !== null && "capture" in o && Boolean(o.capture));
const win = {
  addEventListener: (type: string, fn: EventListener, o?: unknown) =>
    (isCapture(o) ? phases.capture : phases.bubble).addEventListener(type, fn),
  removeEventListener: (type: string, fn: EventListener, o?: unknown) =>
    (isCapture(o) ? phases.capture : phases.bubble).removeEventListener(type, fn),
  dispatch(event: Event) {
    let stopped = false;
    const stop = event.stopImmediatePropagation.bind(event);
    event.stopImmediatePropagation = () => {
      stopped = true;
      stop();
    };
    phases.capture.dispatchEvent(event);
    if (!stopped) phases.bubble.dispatchEvent(Object.assign(new Event(event.type), event));
  },
};
const captured = new Set<number>();
const body = new FakeElement({ x: 0, y: 0, w: 0, h: 0 }, {});
Object.assign(globalThis, {
  window: Object.assign(win, { setInterval, clearInterval }),
  document: {
    body,
    documentElement: {
      setPointerCapture: (id: number) => void captured.add(id),
      releasePointerCapture: (id: number) => void captured.delete(id),
    },
    // A dragged card has pointer-events: none, so the point goes through it.
    elementFromPoint: (x: number, y: number) =>
      hitOrder.find((el) => !el.classes.has("is-dragging") && inside(el.box, x, y)) ?? null,
    querySelector: (selector: string) => Object.values(cards).find((el) => selector.includes(`"${el.dataset.card}"`)),
  },
});

// ---- Helpers ---------------------------------------------------------------

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
const live = (layout: Layout | undefined) => layout?.live;
const last = <T>(list: T[]): T | undefined => list[list.length - 1];

function harness() {
  let layout = defaultLayout();
  const previews: Layout[] = [];
  const commits: Layout[] = [];
  return {
    previews,
    commits,
    layout: () => layout,
    host: {
      layout: () => layout,
      preview: (next: Layout) => {
        layout = next;
        previews.push(next);
      },
      commit: (next: Layout) => {
        layout = next;
        commits.push(next);
      },
    },
  };
}

function down(id: keyof typeof cards, h: ReturnType<typeof harness>, button = 0) {
  const el = cards[id];
  const box = el.getBoundingClientRect();
  startCardDrag(
    {
      button,
      pointerId: 1,
      clientX: box.left + 20,
      clientY: box.top + 20,
      currentTarget: el,
      preventDefault() {},
    } as unknown as PointerEvent,
    id,
    h.host,
  );
}
function fire(type: string, props: Record<string, unknown> = {}) {
  const event = Object.assign(new Event(type), props);
  win.dispatch(event);
  return event;
}
const move = (x: number, y: number, buttons = 1) =>
  fire("pointermove", { clientX: x, clientY: y, buttons, pointerType: "mouse" });
const idle = () =>
  !Object.values(cards).some((el) => el.classes.has("is-dragging")) && !body.classes.has("is-card-dragging");

// ---- Checks ----------------------------------------------------------------

// A drag over the upper half of another card previews the card before it; release saves.
{
  const h = harness();
  down("burn", h);
  assert(cards.burn.classes.has("is-dragging") && body.classes.has("is-card-dragging"), "the drag did not start");
  assert(captured.has(1), "the pointer was not captured");
  move(300, 200);
  assert(same(live(last(h.previews))?.left, ["burn", "weekly-quota"]), `upper half: ${live(last(h.previews))?.left}`);
  assert(!h.commits.length, "a move saved the layout");
  fire("pointerup");
  assert(same(live(last(h.commits))?.left, ["burn", "weekly-quota"]), "release did not save the previewed layout");
  assert(!live(last(h.commits))?.right.length, "the card stayed in its old lane");
  assert(idle() && !captured.size, "release left the drag look or the pointer capture");
}

// The lower half of a card puts it after that card.
{
  const h = harness();
  down("agent-peaks", h);
  move(300, 600);
  fire("pointerup");
  assert(
    same(live(last(h.commits))?.bottom, ["active-agents", "agent-peaks", "agent-hours"]),
    "lower half did not keep it after",
  );
  down("active-agents", h);
  move(300, 760);
  fire("pointerup");
  assert(
    same(live(last(h.commits))?.bottom, ["agent-peaks", "active-agents", "agent-hours"]),
    "lower half did not put it after",
  );
}

// Over its own empty slot (its lane, no other card), the card stays where it is.
{
  const h = harness();
  down("active-agents", h);
  move(300, 500);
  assert(!h.previews.length, `hovering its own slot moved the card: ${live(last(h.previews))?.bottom}`);
  fire("pointerup");
  assert(
    same(live(last(h.commits))?.bottom, ["active-agents", "agent-hours", "agent-peaks"]),
    "release over its own slot moved it",
  );
}

// An empty lane takes the card at its end.
{
  const h = harness();
  down("burn", h);
  move(500, 130);
  fire("pointerup");
  assert(same(live(last(h.commits))?.top, ["burn"]), `empty top lane: ${live(last(h.commits))?.top}`);
}

// Escape puts the layout back, saves nothing, and keeps other Escape handlers (edit mode) out.
{
  const h = harness();
  let outer = 0;
  const onKey = () => outer++;
  win.addEventListener("keydown", onKey);
  down("burn", h);
  move(300, 200);
  fire("keydown", { key: "Escape" });
  assert(same(h.layout(), defaultLayout()), "Escape did not restore the layout");
  assert(!h.commits.length, "Escape saved the layout");
  assert(outer === 0, "Escape during a drag also reached the edit-mode handler");
  assert(idle(), "Escape left the drag look");
  fire("keydown", { key: "Escape" });
  assert(outer === 1, "after the drag, Escape no longer reaches the edit-mode handler");
  win.removeEventListener("keydown", onKey);
}

// A lost focus (Alt+Tab) cancels the drag.
{
  const h = harness();
  down("burn", h);
  move(300, 200);
  fire("blur");
  assert(same(h.layout(), defaultLayout()) && !h.commits.length && idle(), "blur did not cancel the drag");
}

// A move with no button pressed (released outside the window) drops the card.
{
  const h = harness();
  down("burn", h);
  move(300, 200);
  move(300, 200, 0);
  assert(same(live(last(h.commits))?.left, ["burn", "weekly-quota"]), "a release outside the window was lost");
  assert(idle(), "a release outside the window left the drag running");
  fire("pointerup");
  assert(h.commits.length === 1, "a later release saved again");
}

// A second drag cancels the first: one drag at a time.
{
  const h = harness();
  down("burn", h);
  move(300, 200);
  down("agent-peaks", h);
  assert(same(live(h.layout())?.right, ["burn"]), "the first drag was not put back");
  assert(!cards.burn.classes.has("is-dragging") && cards["agent-peaks"].classes.has("is-dragging"), "two drags ran");
  fire("pointerup");
  assert(h.commits.length === 1, `one release should save once, saved ${h.commits.length} times`);
}

// Dropped on a view in the sidebar, the card moves to that view, same lane, at the end.
{
  const h = harness();
  down("burn", h);
  move(50, 390);
  assert(usageView.classes.has("is-drop-target"), "the sidebar view is not marked as the target");
  fire("pointerup");
  const saved = last(h.commits);
  assert(saved && last(saved.usage.right) === "burn", `sidebar drop: usage right = ${saved?.usage.right}`);
  assert(!saved?.live.right.includes("burn"), "the card stayed in Live");
  assert(!usageView.classes.has("is-drop-target"), "the sidebar mark stayed");
}

// Only the main button starts a drag.
{
  const h = harness();
  down("burn", h, 2);
  move(300, 200);
  fire("pointerup");
  assert(!h.previews.length && !h.commits.length && idle(), "a right-button press started a drag");
}

if (failures.length) throw new Error(`cardDrag checks failed:\n${failures.join("\n")}`);
console.log("cardDrag checks passed");
