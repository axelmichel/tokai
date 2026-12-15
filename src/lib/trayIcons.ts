import { createSignal } from "solid-js";
import { LOGOS } from "../components/icons";
import { getThemeById } from "./theme";
import { type TrayRing, trayRings } from "./trayRings";
import { trayStatus } from "./trayStatus";
import type { UsageSnapshot } from "./types";
import { setTrayRings, setTrayStatus } from "./windowMode";

// ---- Settings → Tray ------------------------------------------------------

/** `rings`: one ring per tool in the tray, the user's choice; off (the default): the single Tokai icon. `hidden`: tools left out. */
export type TrayPrefs = { rings: boolean; hidden: string[] };

const KEY = "tokai.tray.v1";
const DEFAULT: TrayPrefs = { rings: false, hidden: [] };

function readTrayPrefs(): TrayPrefs {
  try {
    const raw = JSON.parse(localStorage.getItem(KEY) ?? "null");
    return {
      rings: typeof raw?.rings === "boolean" ? raw.rings : DEFAULT.rings,
      hidden: Array.isArray(raw?.hidden) ? raw.hidden.filter((s: unknown) => typeof s === "string") : [],
    };
  } catch {
    return DEFAULT;
  }
}

const [prefs, setPrefs] = createSignal<TrayPrefs>(readTrayPrefs());

/** The tray settings, shared by Settings and the panel that applies them. */
export const trayPrefs = prefs;

export function storeTrayPrefs(next: TrayPrefs): void {
  setPrefs(next);
  try {
    localStorage.setItem(KEY, JSON.stringify(next));
  } catch {
    // ignore quota / private mode
  }
}

// ---- Drawing --------------------------------------------------------------

/**
 * Icon edge in pixels. Tray hosts shrink a large picture with a cheap filter (64 px into a 16–24 px
 * slot loses detail and turns jagged), so the ring is sent close to the size it shows at: 32 px, or
 * 64 px on a HiDPI screen.
 */
const ringSize = () => (window.devicePixelRatio >= 1.5 ? 64 : 32);
/** The ring is drawn this many times larger, then halved step by step: smooth edges in any web engine. */
const OVERSAMPLE = 4;
/** The drawing's own units: every measure below is out of 64. */
const UNITS = 64;

/** A tool's mark colors, read from the panel's `.brand-mark--<tool>` rule so tray and panel match. */
function brand(source: string): { ink: string; tint: string } {
  const probe = document.createElement("span");
  probe.className = `brand-mark brand-mark--${source}`;
  probe.style.display = "none";
  document.body.appendChild(probe);
  const style = getComputedStyle(probe);
  const colors = { ink: style.color || "white", tint: style.backgroundColor };
  probe.remove();
  return colors;
}

/** The ring's track: a neutral gray that reads on dark and on light bars. */
const TRACK = "rgba(128, 128, 128, 0.5)";
const RING = { r: 26, width: 10 };

/** Half the size, each pixel the mean of four: an exact, engine-independent downscale. */
function halve(from: HTMLCanvasElement): HTMLCanvasElement {
  const to = document.createElement("canvas");
  to.width = to.height = from.width / 2;
  const g = to.getContext("2d");
  if (g) {
    g.imageSmoothingEnabled = true;
    g.drawImage(from, 0, 0, to.width, to.height);
  }
  return to;
}

/**
 * A tool's tray icon, `size` pixels square on a clear background, made for 16–32 px slots:
 * - the usage arc, clockwise from the top, in the theme color of the ring's tone, on a gray track;
 * - a white notch across the ring where today's even share ends, with a gap on each side so it
 *   also reads as a break in the ring on a light bar;
 * - the tool's mark in its own colors on a solid disc in the middle;
 * - a red "!" dot top-right while the tool is blocked.
 * Returns the canvas; `ringPixels` reads its RGBA for the tray.
 */
export function drawRing(ring: TrayRing, themeId: string, size = ringSize()): HTMLCanvasElement {
  const theme = getThemeById(themeId);
  let canvas = document.createElement("canvas");
  canvas.width = canvas.height = size * OVERSAMPLE;
  const g = canvas.getContext("2d");
  if (!g) return canvas;
  g.scale(canvas.width / UNITS, canvas.width / UNITS);
  const c = UNITS / 2;
  const top = -Math.PI / 2;
  const at = (pct: number) => top + (Math.min(Math.max(pct, 0), 100) / 100) * 2 * Math.PI;
  const { r, width } = RING;
  const cut = (draw: () => void) => {
    g.globalCompositeOperation = "destination-out";
    draw();
    g.globalCompositeOperation = "source-over";
  };

  g.lineWidth = width;
  g.strokeStyle = TRACK;
  g.beginPath();
  g.arc(c, c, r, 0, 2 * Math.PI);
  g.stroke();
  if (ring.used > 0) {
    // The track under the arc is cleared first, so the arc keeps its own color.
    const arc = () => {
      g.beginPath();
      g.arc(c, c, r, top, at(ring.used));
      g.stroke();
    };
    g.strokeStyle = "black";
    cut(arc);
    g.strokeStyle = theme[ring.tone];
    arc();
  }

  if (ring.budget !== null) {
    const a = at(ring.budget);
    const notch = (lineWidth: number) => {
      g.lineWidth = lineWidth;
      g.beginPath();
      g.moveTo(c + Math.cos(a) * (r - width / 2), c + Math.sin(a) * (r - width / 2));
      g.lineTo(c + Math.cos(a) * (r + width / 2), c + Math.sin(a) * (r + width / 2));
      g.stroke();
    };
    g.strokeStyle = "black";
    cut(() => notch(9));
    g.strokeStyle = "white";
    notch(4.5);
  }

  // The mark, on a solid disc inside the ring.
  const colors = brand(ring.source);
  const disc = r - width / 2 - 2.5;
  for (const fill of [theme.bg, colors.tint]) {
    g.fillStyle = fill;
    g.beginPath();
    g.arc(c, c, disc, 0, 2 * Math.PI);
    g.fill();
  }
  const logo = LOGOS[ring.source as keyof typeof LOGOS];
  if (logo) {
    const box = 25;
    g.save();
    g.translate(c - box / 2, c - box / 2);
    g.scale(box / logo.box, box / logo.box);
    g.fillStyle = colors.ink;
    g.fill(new Path2D(logo.d), logo.evenodd ? "evenodd" : "nonzero");
    g.restore();
  }

  if (ring.alert) {
    const [bx, by, br] = [49, 15, 13];
    g.fillStyle = "black";
    cut(() => {
      g.beginPath();
      g.arc(bx, by, br + 3, 0, 2 * Math.PI);
      g.fill();
    });
    g.fillStyle = theme.bad;
    g.beginPath();
    g.arc(bx, by, br, 0, 2 * Math.PI);
    g.fill();
    g.fillStyle = "white";
    g.fillRect(bx - 2.25, by - 8, 4.5, 10);
    g.fillRect(bx - 2.25, by + 4, 4.5, 4.5);
  }

  for (let step = OVERSAMPLE; step > 1; step /= 2) canvas = halve(canvas);
  return canvas;
}

/** The ring's RGBA pixels, row by row, as the tray takes them, with the icon's edge. */
function ringPixels(ring: TrayRing, themeId: string): { rgba: number[]; size: number } {
  const canvas = drawRing(ring, themeId);
  const size = canvas.width;
  const data = canvas.getContext("2d")?.getImageData(0, 0, size, size).data;
  return { rgba: data ? Array.from(data) : [], size };
}

/** The tray for a complete snapshot: the Tokai icon's tooltip, menu line and dot, then the rings. */
export function showTray(snapshot: UsageSnapshot, themeId: string): void {
  const { tooltip, menu, warn } = trayStatus(snapshot);
  void setTrayStatus(tooltip, menu, warn);
  showTrayRings(snapshot, themeId);
}

/** What decides a ring's picture: a refresh that changes none of it sends no pixels. */
const pictureOf = (ring: TrayRing, themeId: string) =>
  [themeId, ringSize(), ring.source, ring.used, ring.budget, ring.tone, ring.alert].join("|");

/** The picture last sent for each tool, and the whole request last sent. */
const sentPictures = new Map<string, string>();
let sentRequest = "";

/**
 * Settings → Tray applied: a ring per kept tool, or none (the Tokai icon). Reads `trayPrefs`,
 * so effects follow it; colors come from the theme. Nothing is sent when nothing changed, and
 * a ring's pixels only when its picture did.
 */
function showTrayRings(snapshot: UsageSnapshot, themeId: string): void {
  const prefs = trayPrefs();
  const rings = prefs.rings ? trayRings(snapshot, prefs.hidden, Date.now() / 1000) : [];
  const pictures = new Map(rings.map((ring) => [ring.id, pictureOf(ring, themeId)]));
  const request = JSON.stringify(rings.map((ring) => [pictures.get(ring.id), ring.lines, ring.tip]));
  if (request === sentRequest) return;
  const send = (all: boolean) =>
    setTrayRings(
      rings.map((ring) => {
        const same = !all && sentPictures.get(ring.id) === pictures.get(ring.id);
        const picture = same ? { rgba: null, size: ringSize() } : ringPixels(ring, themeId);
        return { id: ring.id, ...picture, lines: ring.lines, tip: ring.tip };
      }),
    );
  void send(false)
    .then((kept) => kept || send(true))
    .then(() => {
      sentRequest = request;
      sentPictures.clear();
      for (const [tool, picture] of pictures) sentPictures.set(tool, picture);
    });
}
