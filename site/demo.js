// Live demos: the real Tokai UI (its web build, on sample data, at demo/)
// takes the place of each screenshot and plays a short tour by clicking its
// own tabs and buttons. Without this script, or if the demo cannot load, the
// screenshot stays. A visitor who clicks into a demo stops its tour and has
// the app to themselves. With reduced motion the demos load but never play.
//
// Markup: <figure class="demo" data-demo="hero|usage|live|checkup"
//   data-src="demo/?…" data-w="384" data-h="784"> with the screenshot inside.

// The words the tours look for, in the app's other languages (src/locales/): a
// visitor can switch the demo's language, and a replay or the next demo keeps it.
const WORDS = {
  "All Sources": ["Todas as fontes", "Todas las fuentes"],
  "Other models": ["Outros modelos", "Otros modelos"],
  "Auto Fix": ["Correção automática", "Corrección automática"],
  "Cancel": ["Cancelar"],
  "All": ["Todos"],
};
const inAnyLanguage = (label) => [label, ...(WORDS[label] ?? [])];

const REDUCED = matchMedia("(prefers-reduced-motion: reduce)").matches;

// The demo keeps its settings in this origin's localStorage, like the app.
// Start every visit from the sample data's defaults: only Tokai's own keys.
for (const key of Object.keys(localStorage)) {
  if (key.startsWith("tokai")) localStorage.removeItem(key);
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** A demo frame: loads its iframe, scales it to fit, and runs its tour while on screen. */
class Demo {
  constructor(figure) {
    this.figure = figure;
    this.w = Number(figure.dataset.w);
    this.h = Number(figure.dataset.h);
    this.visible = false;
    this.taken = false; // the visitor clicked in: no more tour
    this.run = 0; // bumped on replay, so an old tour stops
    this.wake = null;
  }

  load() {
    if (this.frame) return;
    const frame = document.createElement("iframe");
    frame.src = this.figure.dataset.src;
    frame.title = this.figure.dataset.title || "Live demo of Tokai with sample data";
    frame.width = String(this.w);
    frame.height = String(this.h);
    frame.loading = "eager";
    frame.className = "demo__frame";
    frame.addEventListener("load", () => this.ready(), { once: true });
    this.frame = frame;
    this.figure.append(frame);
    this.fit();
    new ResizeObserver(() => this.fit()).observe(this.figure);
  }

  fit() {
    const scale = this.figure.clientWidth / this.w;
    if (scale > 0) this.figure.style.setProperty("--demo-scale", String(scale));
  }

  ready() {
    const doc = this.frame.contentDocument;
    if (!doc) return; // another origin: leave the screenshot
    // Match the page's dark scheme (a mismatch paints an opaque white backdrop
    // behind the frame). The hero panel floats on the page; the Analytics
    // window keeps its own background.
    const style = doc.createElement("style");
    style.textContent =
      ":root{color-scheme:dark}" +
      (this.figure.dataset.demo === "hero" ? "html,body,#root{background:transparent!important}" : "");
    doc.head.append(style);
    if (this.figure.dataset.demo === "hero") this.heroOnly(doc);
    // Any click, key or wheel inside is the visitor taking over.
    for (const type of ["pointerdown", "keydown", "wheel"]) {
      doc.addEventListener(type, (event) => event.isTrusted && this.takeOver(), { capture: true, passive: true });
    }
    // Let the app paint before the frame fades in over the screenshot.
    setTimeout(() => this.figure.classList.add("is-live"), 350);
    this.start();
  }

  /**
   * The panel demo: the frame grows with the panel (a first launch adds its
   * "Found …" line), and anything that would open Analytics inside the small
   * panel frame (Open Analytics…, the Use … now line) scrolls to the
   * Analytics demo on the page instead.
   */
  heroOnly(doc) {
    const grow = () => {
      this.frame.height = String(Math.max(this.h, doc.documentElement.scrollHeight));
    };
    new ResizeObserver(grow).observe(doc.body);
    grow();
    doc.addEventListener(
      "click",
      (event) => {
        const hit = event.target.closest?.("button");
        if (!hit || !(hit.classList.contains("panel__analytics") || hit.classList.contains("use-first"))) return;
        event.preventDefault();
        event.stopPropagation();
        document.getElementById("analytics-title")?.closest("section")?.scrollIntoView({
          behavior: REDUCED ? "auto" : "smooth",
          block: "start",
        });
      },
      { capture: true },
    );
  }

  takeOver() {
    if (this.taken) return;
    this.taken = true;
    window.tokaiCount?.(`demo-used-${this.figure.dataset.demo}`, true);
    this.figure.classList.add("is-yours");
    this.resume();
  }

  start() {
    if (REDUCED || this.taken) return;
    const tour = TOURS[this.figure.dataset.demo];
    if (tour) {
      window.tokaiCount?.(`demo-played-${this.figure.dataset.demo}`, true);
      tour(this, ++this.run).catch(() => {});
    }
  }

  /** Reload the demo and play its tour from the start (the hero's first launch again). */
  replay() {
    window.tokaiCount?.(`demo-replayed-${this.figure.dataset.demo}`, true);
    this.taken = false;
    this.figure.classList.remove("is-yours", "is-live");
    this.run++;
    this.frame.addEventListener("load", () => this.ready(), { once: true });
    this.frame.contentWindow?.location.reload();
  }

  setVisible(visible) {
    this.visible = visible;
    if (visible) this.resume();
  }

  resume() {
    const wake = this.wake;
    this.wake = null;
    wake?.();
  }

  /** Waits `ms` of on-screen time; throws once the tour is over (taken over or replayed). */
  async step(run, ms) {
    let left = ms;
    while (left > 0) {
      if (this.taken || run !== this.run) throw new Error("tour over");
      if (!this.visible || document.hidden) {
        await new Promise((resolve) => (this.wake = resolve));
        continue;
      }
      const chunk = Math.min(left, 250);
      await sleep(chunk);
      left -= chunk;
    }
    if (this.taken || run !== this.run) throw new Error("tour over");
  }

  /** The first button in the demo whose text (or title) contains `label`. */
  button(label, scope = "button") {
    const doc = this.frame.contentDocument;
    const words = inAnyLanguage(label);
    return [...doc.querySelectorAll(scope)].find((el) =>
      words.some((word) => el.textContent.trim().includes(word) || el.getAttribute("title")?.includes(word)),
    );
  }

  click(label, scope) {
    this.button(label, scope)?.click();
  }

  /** Picks `label` in the first <select> that offers it (the burn gauge's limit). */
  choose(label) {
    for (const select of this.frame.contentDocument.querySelectorAll("select")) {
      const option = [...select.options].find((o) => inAnyLanguage(label).some((word) => o.textContent.includes(word)));
      if (!option) continue;
      select.value = option.value;
      select.dispatchEvent(new Event("change", { bubbles: true }));
      return;
    }
  }

  /** Smoothly scrolls the demo's main scroller to `top`. */
  scrollTo(top) {
    const doc = this.frame.contentDocument;
    const scroller = [...doc.querySelectorAll("main, .analytics__main, .analytics__content, [class*='scroll']")].find(
      (el) => el.scrollHeight > el.clientHeight + 20,
    );
    (scroller || doc.scrollingElement)?.scrollTo({ top, behavior: "smooth" });
  }
}

// ---- Tours: what each demo does on its own ----

const TOURS = {
  // The panel's first launch (tools found one by one), then a walk through the tabs.
  async hero(d, run) {
    await d.step(run, 5200);
    for (;;) {
      for (const [tab, ms] of [["Codex", 2800], ["Cursor", 3000], ["Claude", 2800], ["All", 4200]]) {
        d.click(tab, "button.panel__tab");
        await d.step(run, ms);
      }
    }
  },
  // Tokens by day: the range, then one tool at a time.
  async usage(d, run) {
    await d.step(run, 2400);
    for (;;) {
      for (const [label, ms] of [["30D", 2600], ["7D", 2200], ["Claude Code", 2400], ["Codex", 2400], ["All Sources", 2800]]) {
        d.click(label);
        await d.step(run, ms);
      }
    }
  },
  // The burn: all tools, then Cursor's own limits, then one Cursor limit's gauge.
  async live(d, run) {
    await d.step(run, 2800);
    for (;;) {
      d.click("Cursor");
      await d.step(run, 3200);
      d.choose("Other models");
      await d.step(run, 3000);
      d.click("Codex");
      await d.step(run, 3000);
      d.click("All Sources");
      await d.step(run, 3600);
    }
  },
  // Settings against targets, down the list, and the Auto Fix list (opened, never applied).
  async checkup(d, run) {
    await d.step(run, 2600);
    for (;;) {
      d.scrollTo(420);
      await d.step(run, 2600);
      d.scrollTo(0);
      await d.step(run, 1600);
      d.click("Auto Fix");
      await d.step(run, 3600);
      d.frame.contentDocument.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
      d.click("Cancel");
      await d.step(run, 2400);
    }
  },
};

// ---- Wiring ----

const demos = [...document.querySelectorAll("figure.demo[data-src]")].map((figure) => {
  const demo = new Demo(figure);
  figure.querySelector(".demo__replay")?.addEventListener("click", () => demo.replay());
  return demo;
});

if ("IntersectionObserver" in window && "ResizeObserver" in window) {
  // Load a little before it scrolls in; play only while at least a third shows.
  const near = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) {
        if (!entry.isIntersecting) continue;
        demos.find((d) => d.figure === entry.target)?.load();
        near.unobserve(entry.target);
      }
    },
    { rootMargin: "600px 0px" },
  );
  const seen = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) demos.find((d) => d.figure === entry.target)?.setVisible(entry.isIntersecting);
    },
    { threshold: 0.35 },
  );
  for (const demo of demos) {
    near.observe(demo.figure);
    seen.observe(demo.figure);
  }
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) for (const demo of demos) if (demo.visible) demo.resume();
  });
}
