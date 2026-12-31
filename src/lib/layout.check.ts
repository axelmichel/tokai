/**
 * Self-check for the start view and the card layout. Run:
 * `node --import tsx src/lib/layout.check.ts`.
 */
import {
  clickPin,
  defaultLayout,
  dropCard,
  type Layout,
  moveCard,
  nudgeCard,
  pinnedFirst,
  placementOf,
  readLayout,
  readStartView,
  resolveStartView,
  sanitizeLayout,
  startView,
  storeLayout,
  storeStartView,
  togglePin,
} from "./layout.ts";

const failures: string[] = [];
const assert = (ok: unknown, msg: string) => void (ok || failures.push(msg));
const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
const allCards = (layout: Layout) => Object.values(layout).flatMap((lanes) => Object.values(lanes).flat());

// A localStorage stand-in for Node.
const store = new Map<string, string>();
(globalThis as { localStorage?: unknown }).localStorage = {
  getItem: (key: string) => store.get(key) ?? null,
  setItem: (key: string, value: string) => void store.set(key, value),
  removeItem: (key: string) => void store.delete(key),
};

// Start view: default, saved, and garbage.
assert(readStartView() === "panel:all", "no saved start view should open the All tab");
storeStartView("analytics:live");
assert(readStartView() === "analytics:live", "a saved start view is not read back");
assert(startView() === "analytics:live", "the start view signal does not follow a store");
storeStartView("analytics:models");
assert(startView() === "analytics:models", "the start view signal kept an old pin");
store.set("tokai.startView", "panel:nope");
assert(readStartView() === "panel:all", "an unknown saved start view should fall back to All");

assert(same(resolveStartView("panel:codex"), { window: "panel", tab: "codex" }), "panel:codex resolves wrong");
assert(
  same(resolveStartView("analytics:limits"), { window: "analytics", tab: "analytics", section: "limits" }),
  "analytics:limits resolves wrong",
);
assert(
  same(resolveStartView("checkup"), { window: "analytics", tab: "checkup", section: "usage" }),
  "checkup resolves wrong",
);

// Sidebar: the pinned view comes first, one view at most, the rest keep their order.
{
  const views = [{ id: "usage" }, { id: "live" }, { id: "models" }, { id: "limits" }] as const;
  const ids = (pinned: Parameters<typeof pinnedFirst>[1]) => pinnedFirst(views, pinned).map((v) => v.id);
  assert(same(ids("panel:all"), ["usage", "live", "models", "limits"]), `no pin reordered: ${ids("panel:all")}`);
  assert(
    same(ids("analytics:limits"), ["limits", "usage", "live", "models"]),
    `pinned Limits: ${ids("analytics:limits")}`,
  );
  assert(
    same(ids("analytics:models"), ["models", "usage", "live", "limits"]),
    `pinned Models: ${ids("analytics:models")}`,
  );
  assert(same(ids("checkup"), ["usage", "live", "models", "limits"]), `a non-view pin reordered: ${ids("checkup")}`);
  const pin = (
    current: Parameters<typeof togglePin>[0],
    view: Parameters<typeof togglePin>[1],
    before = null as Parameters<typeof togglePin>[2],
  ) => togglePin(current, view, before);
  assert(
    same(pin("panel:claude", "analytics:live"), { view: "analytics:live", beforePin: "panel:claude" }),
    "a pin did not remember where Tokai opened",
  );
  assert(
    same(pin("analytics:live", "analytics:live", "panel:claude"), { view: "panel:claude", beforePin: null }),
    "unpinning did not go back where it came from",
  );
  assert(
    same(pin("analytics:live", "analytics:live"), { view: "panel:all", beforePin: null }),
    "unpinning with nothing remembered should open All",
  );
  assert(
    same(pin("analytics:live", "analytics:models", "panel:claude"), {
      view: "analytics:models",
      beforePin: "panel:claude",
    }),
    "a second pin forgot the first place",
  );
  // Through storage: Claude, pin Live, pin Models, unpin Models: back on Claude.
  storeStartView("panel:claude");
  clickPin("analytics:live");
  clickPin("analytics:models");
  clickPin("analytics:models");
  assert(startView() === "panel:claude", `unpin after two pins opened ${startView()}`);
  // Open on in Settings is a choice of its own: a later unpin does not undo it.
  clickPin("analytics:live");
  storeStartView("panel:codex");
  clickPin("analytics:models");
  clickPin("analytics:models");
  assert(startView() === "panel:codex", `unpin after a Settings choice opened ${startView()}`);
  // One pin at a time: pinning another view replaces the first.
  storeStartView("analytics:limits");
  storeStartView("analytics:live");
  assert(same(ids(startView()), ["live", "usage", "models", "limits"]), `two pins at once: ${ids(startView())}`);
}

// The default layout holds every card once.
{
  const cards = allCards(defaultLayout());
  assert(cards.length === new Set(cards).size, "the default layout repeats a card");
  assert(cards.length === 14, `the default layout should hold 14 cards, holds ${cards.length}`);
}

// Move across views, then within a lane.
{
  let layout = moveCard(defaultLayout(), "heatmap", { view: "live", lane: "top", index: 0 });
  assert(same(placementOf(layout, "heatmap"), { view: "live", lane: "top", index: 0 }), "heatmap did not move to Live");
  assert(!layout.usage.left.includes("heatmap"), "heatmap stays in Usage after the move");
  // Settings → Layout's ↑ and ↓, for the keyboard.
  {
    let nudged = dropCard(layout, "share", "tokens", true);
    nudged = nudgeCard(nudged, "share", -1);
    assert(same(nudged.usage.left, ["share", "tokens", "top-models"]), `nudge up gave ${nudged.usage.left}`);
    nudged = nudgeCard(nudged, "share", -1);
    assert(nudged.usage.left[0] === "share", "nudging the first card up moved it");
    nudged = nudgeCard(nudged, "tokens", 1);
    assert(same(nudged.usage.left, ["share", "top-models", "tokens"]), `nudge down gave ${nudged.usage.left}`);
  }
  // Drag and drop: before or after another card, in the same lane or another one.
  layout = dropCard(layout, "share", "tokens", false);
  assert(same(layout.usage.left, ["share", "tokens", "top-models"]), `drop before gave ${layout.usage.left}`);
  layout = dropCard(layout, "share", "tokens", true);
  assert(same(layout.usage.left, ["tokens", "share", "top-models"]), `drop just after gave ${layout.usage.left}`);
  layout = dropCard(layout, "tokens", "top-models", true);
  assert(same(layout.usage.left, ["share", "top-models", "tokens"]), `drop after the last gave ${layout.usage.left}`);
  assert(dropCard(layout, "tokens", "tokens", true) === layout, "a drop on itself changed the layout");
  layout = dropCard(layout, "limits-now", "share", false);
  assert(same(layout.usage.left, ["limits-now", "share", "top-models", "tokens"]), "a drop from the other column");
  assert(!layout.usage.right.length, "the dropped card stayed in its old column");
  layout = dropCard(layout, "burn", "heatmap", true);
  assert(
    same(placementOf(layout, "burn"), { view: "live", lane: "top", index: 1 }),
    "a drop does not follow its target",
  );
  assert(allCards(layout).length === 14, "a drop lost or added a card");
  const fresh = defaultLayout();
  moveCard(fresh, "stats", { view: "models", lane: "bottom" });
  assert(same(fresh, defaultLayout()), "moveCard changed the layout it was given");
}

// A saved layout is cleaned up: unknown entries go, repeats go, missing cards come back home.
{
  const layout = sanitizeLayout({
    usage: { top: ["stats", "stats", "bogus"], left: "not a list", right: [], bottom: [] },
    live: { top: ["tokens"], left: [], right: [], bottom: [], middle: ["burn"] },
    nowhere: { top: ["models"] },
  });
  assert(same(layout.usage.top, ["stats"]), `repeats or unknown cards survived: ${layout.usage.top}`);
  assert(placementOf(layout, "tokens")?.view === "live", "a moved card went back to its default view");
  assert(placementOf(layout, "burn")?.lane === "right", "a card in an unknown lane did not go back home");
  assert(placementOf(layout, "models")?.view === "models", "a card in an unknown view did not go back home");
  assert(allCards(layout).length === 14, "sanitize lost or added a card");
  assert(same(sanitizeLayout(null), defaultLayout()), "no saved layout should give the default");
  assert(same(sanitizeLayout("garbage"), defaultLayout()), "a garbage layout should give the default");
}

// The layout survives a save and a read (a relaunch).
{
  const layout = moveCard(defaultLayout(), "limits-now", { view: "usage", lane: "top", index: 0 });
  storeLayout(layout);
  assert(same(readLayout(), layout), "the saved layout does not read back the same");
  store.set("tokai.layout.v1", "{not json");
  assert(same(readLayout(), defaultLayout()), "a corrupt saved layout should give the default");
}

if (failures.length) throw new Error(`layout checks failed:\n${failures.join("\n")}`);
console.log("layout checks passed");
