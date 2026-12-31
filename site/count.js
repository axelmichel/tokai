// Tokai site: counts a few named clicks with GoatCounter (#122). No cookies, no
// personal data, and only on this site: the app has no telemetry (AGENTS.md).
// GoatCounter's own script is added by scripts/build-site.mjs only when the
// GOATCOUNTER_CODE repository variable is set; without it, tokaiCount does nothing.
// It never counts on localhost. To see the events there, open a page with ?count:
// each one shows in a corner list instead.

(() => {
  const local = ["localhost", "127.0.0.1", "[::1]"].includes(location.hostname);
  const debug = local && new URLSearchParams(location.search).has("count");
  const once = new Set();
  let list = null;

  function show(name) {
    if (!list) {
      list = document.createElement("ol");
      list.setAttribute("aria-label", "Counted events (local preview)");
      Object.assign(list.style, {
        position: "fixed",
        right: "12px",
        bottom: "12px",
        zIndex: "1000",
        margin: "0",
        padding: "10px 14px 10px 32px",
        maxHeight: "40vh",
        overflow: "auto",
        font: "12px/1.6 ui-monospace, monospace",
        color: "var(--color-ink)",
        background: "var(--color-paper)",
        border: "1px solid var(--color-rule)",
        borderRadius: "8px",
      });
      document.body.append(list);
    }
    const item = document.createElement("li");
    item.textContent = name;
    list.append(item);
    list.scrollTop = list.scrollHeight;
  }

  /** Counts `name` as an event; with `onlyOnce`, at most once per page view. */
  window.tokaiCount = (name, onlyOnce = false) => {
    if (onlyOnce) {
      if (once.has(name)) return;
      once.add(name);
    }
    if (debug) show(name);
    window.goatcounter?.count?.({ path: name, title: name, event: true });
  };
})();
