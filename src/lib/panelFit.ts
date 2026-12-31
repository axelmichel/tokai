import { onCleanup, onMount } from "solid-js";
import { fitPanelHeight, notePanelVisit, resetPanelVisit, setPanelShape } from "./windowMode";

/** Set on the page when the window cannot be cut to the panel's round corners. */
const SQUARE = "tokai-square-panel";
/** The panel's height limit on a short screen (#95): its lists scroll inside it. */
const MAX_VAR = "--tokai-panel-max";
/** Window height beyond the panel's own box, so the rounded bottom edge is never clipped. */
const SLACK = 10;

/** Panel-sized views mounted now; the page sizes to content while any is. */
let mounted = 0;

/**
 * Sizes the panel window to a panel element (the quick panel, or a view that
 * takes its place: an update, What's new) and rounds the window's outside
 * corners to match it (Linux; a no-op elsewhere), or squares the panel where the
 * window manager ignores that (#93). Refits on every resize of
 * the element; returns the fit for changes it should not wait for.
 */
export function createPanelFit(element: () => HTMLElement | undefined): () => void {
  let lastHeight = 0;
  let lastShape = "";

  function syncShape(el: HTMLElement, style: CSSStyleDeclaration) {
    const box = el.getBoundingClientRect();
    const rect = {
      x: Math.round(box.left),
      y: Math.round(box.top),
      width: Math.round(box.width),
      height: Math.round(box.height),
      radius: parseFloat(style.borderTopLeftRadius) || 0,
    };
    const key = JSON.stringify(rect);
    if (rect.width <= 0 || rect.height <= 0 || key === lastShape) return;
    lastShape = key;
    void setPanelShape(rect).then((rounded) => {
      // The window manager draws the whole window (#93): round corners would leave black wedges.
      if (!rounded) document.documentElement.classList.add(SQUARE);
    });
  }

  function fit() {
    const el = element();
    if (!el?.isConnected) return; // a fit queued before another view replaced this one
    const style = getComputedStyle(el);
    syncShape(el, style);
    const marginY = (parseFloat(style.marginTop) || 0) + (parseFloat(style.marginBottom) || 0);
    // offsetHeight = content + padding + border; margins sit outside and must
    // be counted or the opaque window clips the rounded bottom edge.
    const height = Math.ceil(el.offsetHeight + marginY + SLACK);
    if (!(height > 0) || height === lastHeight) return;
    lastHeight = height;
    void fitPanelHeight(height).then((cap) => {
      // The window can be no taller than the screen's free space: cap the panel to it.
      if (cap) document.documentElement.style.setProperty(MAX_VAR, `${Math.floor(cap - marginY - SLACK)}px`);
    });
  }

  onMount(() => {
    mounted++;
    document.documentElement.classList.add("tokai-panel-mode");
    fit();
    requestAnimationFrame(() => {
      fit();
      requestAnimationFrame(fit);
    });
    let timer = 0;
    const observer = new ResizeObserver(() => {
      window.clearTimeout(timer);
      timer = window.setTimeout(fit, 16);
    });
    const el = element();
    if (el) observer.observe(el);
    document.addEventListener("pointermove", notePanelVisit, { passive: true });
    document.documentElement.addEventListener("pointerleave", resetPanelVisit);
    window.addEventListener("blur", resetPanelVisit);
    onCleanup(() => {
      window.clearTimeout(timer);
      observer.disconnect();
      document.removeEventListener("pointermove", notePanelVisit);
      document.documentElement.removeEventListener("pointerleave", resetPanelVisit);
      window.removeEventListener("blur", resetPanelVisit);
      if (--mounted === 0) document.documentElement.classList.remove("tokai-panel-mode");
    });
  });

  return fit;
}
