// Tokai download page: the right download and install command for this system.
// Everything works without this script (the links go to the releases page and
// every install command shows); it only picks and fills in.

const REPO = "rsaz/tokai";
const RELEASES = `https://github.com/${REPO}/releases/latest`;

/** "mac", "windows" or "linux", from what the browser says it runs on. */
function detectOs() {
  const hint = (navigator.userAgentData?.platform || navigator.platform || navigator.userAgent || "").toLowerCase();
  if (hint.includes("mac") || /iphone|ipad/.test(hint)) return "mac";
  if (hint.includes("win")) return "windows";
  return "linux";
}

const OS_NAMES = { mac: "macOS", windows: "Windows", linux: "Linux" };

/** The installer a person on this system most likely wants, by asset name. */
const ASSET_FOR = {
  mac: [/_universal\.dmg$/, /\.dmg$/],
  windows: [/_x64-setup\.exe$/, /\.msi$/],
  // A browser cannot tell Debian from Fedora; the AppImage runs on both.
  linux: [/_amd64\.AppImage$/, /_amd64\.deb$/],
};

function pickAsset(assets, os) {
  for (const pattern of ASSET_FOR[os]) {
    const hit = assets.find((a) => pattern.test(a.name));
    if (hit) return hit;
  }
  return null;
}

const os = detectOs();

// ---- Download buttons ----

function setDownload(href, label) {
  for (const id of ["download", "download-again"]) {
    const link = document.getElementById(id);
    if (!link) continue;
    link.href = href;
    link.textContent = label;
  }
}

setDownload(RELEASES, `Download for ${OS_NAMES[os]}`);

// Which system people download for (site/count.js; nothing about the person).
for (const id of ["download", "download-again"]) {
  document.getElementById(id)?.addEventListener("click", () => window.tokaiCount?.(`download-${os}`));
}

fetch(`https://api.github.com/repos/${REPO}/releases/latest`, {
  headers: { Accept: "application/vnd.github+json" },
})
  .then((response) => (response.ok ? response.json() : Promise.reject(response.status)))
  .then((release) => {
    const asset = pickAsset(release.assets || [], os);
    if (asset) setDownload(asset.browser_download_url, `Download for ${OS_NAMES[os]}`);
    const meta = document.getElementById("release-meta");
    if (meta && release.tag_name) {
      const date = new Date(release.published_at);
      const when = Number.isNaN(date.getTime())
        ? ""
        : `, released ${date.toLocaleDateString(undefined, { month: "short", day: "numeric", year: "numeric" })}`;
      meta.textContent = `Version ${release.tag_name.replace(/^v/, "")}${when}. Free and open source.`;
    }
  })
  .catch(() => {
    // No release yet, offline or rate limited: the buttons already point at the releases page.
  });

// ---- Install tabs ----

const tabs = [...document.querySelectorAll('[role="tab"]')];

function select(tab, focus) {
  for (const t of tabs) {
    const on = t === tab;
    t.setAttribute("aria-selected", String(on));
    t.tabIndex = on ? 0 : -1;
    document.getElementById(t.getAttribute("aria-controls"))?.classList.toggle("is-active", on);
  }
  if (focus) tab.focus();
}

for (const tab of tabs) {
  tab.addEventListener("click", () => {
    select(tab, false);
    window.tokaiCount?.(tab.id.replace("tab-", "install-tab-"), true);
  });
  tab.addEventListener("keydown", (event) => {
    const i = tabs.indexOf(tab);
    const next =
      event.key === "ArrowRight" ? tabs[(i + 1) % tabs.length]
      : event.key === "ArrowLeft" ? tabs[(i - 1 + tabs.length) % tabs.length]
      : event.key === "Home" ? tabs[0]
      : event.key === "End" ? tabs[tabs.length - 1]
      : null;
    if (next) {
      event.preventDefault();
      select(next, true);
    }
  });
}

const mine = tabs.find((t) => t.id === `tab-${os}`) || tabs[0];
if (mine) select(mine, false);

// ---- Copy buttons ----

const status = document.getElementById("copy-status");

for (const button of document.querySelectorAll("[data-copy]")) {
  button.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(button.dataset.copy);
      window.tokaiCount?.(`install-copy-${button.closest("[data-os]")?.dataset.os ?? "other"}`);
      button.textContent = "Copied";
      button.classList.add("is-done");
      if (status) status.textContent = "Install command copied to the clipboard.";
      setTimeout(() => {
        button.textContent = "Copy";
        button.classList.remove("is-done");
      }, 2000);
    } catch {
      // Clipboard blocked (insecure context or denied): select the command instead.
      const code = button.parentElement?.querySelector("code");
      if (code) window.getSelection()?.selectAllChildren(code);
      if (status) status.textContent = "Press Ctrl+C or Cmd+C to copy the selected command.";
    }
  });
}

// ---- Screenshots: drop any image that fails to load (its frame keeps the space) ----

for (const img of document.querySelectorAll("[data-slot] img")) {
  if (img.complete && !img.naturalWidth) img.remove();
  else img.addEventListener("error", () => img.remove(), { once: true });
}

// ---- The one scroll reveal: shown when it comes into view (CSS keeps it visible without script) ----

const reveals = document.querySelectorAll(".reveal");
if ("IntersectionObserver" in window && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
  const seen = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) {
        if (!entry.isIntersecting) continue;
        entry.target.classList.add("is-in");
        seen.unobserve(entry.target);
      }
    },
    { rootMargin: "0px 0px -10% 0px" },
  );
  for (const el of reveals) seen.observe(el);
} else {
  for (const el of reveals) el.classList.add("is-in");
}
