import { createSignal, onCleanup } from "solid-js";
import { SidebarIcon } from "../../components/icons";
import { t } from "../../lib/i18n";

/** Same width as the breakpoint in analytics-sidebar.css that turns the sidebar into a drawer. */
const NARROW = "(max-width: 980px)";

export type SidebarDrawer = ReturnType<typeof createSidebarDrawer>;

/**
 * The Analytics sidebar as a drawer, for windows too narrow to show it beside
 * the content (#68). Closing it hands the focus back to the button that opened it.
 */
export function createSidebarDrawer() {
  const narrow = window.matchMedia(NARROW);
  const [open, setOpen] = createSignal(false);
  let button: HTMLButtonElement | undefined;
  function close() {
    if (!open()) return;
    setOpen(false);
    button?.focus();
  }
  // A window widened past the breakpoint shows the sidebar in place: no drawer left open.
  const onWidth = () => !narrow.matches && setOpen(false);
  narrow.addEventListener("change", onWidth);
  onCleanup(() => narrow.removeEventListener("change", onWidth));
  return {
    open,
    close,
    toggle: () => setOpen(!open()),
    /** Escape: true when it closed the drawer, so nothing else takes that key. */
    escape: () => {
      if (!open()) return false;
      close();
      return true;
    },
    setButton: (el: HTMLButtonElement) => {
      button = el;
    },
  };
}

/** "Sources & views": shown in narrow windows only (analytics-sidebar.css). */
export function SidebarMenuButton(props: { drawer: SidebarDrawer }) {
  return (
    <button
      ref={props.drawer.setButton}
      class="analytics__menu"
      type="button"
      aria-controls="analytics-sidebar"
      aria-expanded={props.drawer.open()}
      onClick={props.drawer.toggle}
    >
      <SidebarIcon />
      {t("side.menu")}
    </button>
  );
}
