import { createSignal, onCleanup, onMount } from "solid-js";
import { placeTip } from "../lib/hoverTip";
import "../styles/hover-tip.css";

const TIP_ID = "tokai-hover-tip";

/**
 * Tokai's own hover tip, mounted once per window (issue 165). Any element with a
 * `data-tip` shows it at once, above the row. The system tooltip waits about a second
 * and, on Windows, sits under the pointer. The text is read again every second while
 * it shows, so a countdown in it stays current.
 */
export default function HoverTip() {
  const [text, setText] = createSignal<string | null>(null);
  let box: HTMLDivElement | undefined;
  let target: HTMLElement | null = null;
  let pointerX = 0;
  let timer = 0;

  const hide = () => {
    target?.removeAttribute("aria-describedby");
    target = null;
    window.clearInterval(timer);
    setText(null);
  };

  const update = () => {
    const tip = target?.isConnected ? target.dataset.tip : undefined;
    if (!target || !tip) return hide();
    setText(tip);
    if (!box) return;
    const at = placeTip(
      target.getBoundingClientRect(),
      { width: box.offsetWidth, height: box.offsetHeight },
      pointerX,
      { width: window.innerWidth, height: window.innerHeight },
    );
    box.style.left = `${at.left}px`;
    box.style.top = `${at.top}px`;
  };

  const over = (event: PointerEvent) => {
    if (event.pointerType === "touch") return;
    const el = (event.target as Element | null)?.closest<HTMLElement>("[data-tip]") ?? null;
    if (el === target) return;
    hide();
    if (!el) return;
    target = el;
    // Screen readers hear the tip as the row's description while it shows.
    el.setAttribute("aria-describedby", TIP_ID);
    pointerX = event.clientX;
    update();
    window.clearInterval(timer);
    timer = window.setInterval(update, 1000);
  };

  const out = (event: PointerEvent) => {
    const to = event.relatedTarget as Node | null;
    if (target && !(to && target.contains(to))) hide();
  };

  onMount(() => {
    document.addEventListener("pointerover", over);
    document.addEventListener("pointerout", out);
    document.addEventListener("pointerdown", hide);
    document.addEventListener("scroll", hide, true);
    window.addEventListener("blur", hide);
  });
  onCleanup(() => {
    hide();
    document.removeEventListener("pointerover", over);
    document.removeEventListener("pointerout", out);
    document.removeEventListener("pointerdown", hide);
    document.removeEventListener("scroll", hide, true);
    window.removeEventListener("blur", hide);
  });

  return (
    <div ref={box} class="hover-tip" classList={{ "is-shown": text() !== null }} role="tooltip" id={TIP_ID}>
      {text()}
    </div>
  );
}
