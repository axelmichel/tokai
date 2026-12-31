import { type JSX, Match, Show, Switch } from "solid-js";
import { t } from "../../lib/i18n";
import { createPanelFit } from "../../lib/panelFit";
import { closeTakeover, type Takeover, takeover } from "../../lib/takeover";
import WhatsNew from "../whatsnew/WhatsNew";
import UpdateCard from "./UpdateCard";

function View(props: { takeover: Takeover }) {
  return (
    <Switch>
      <Match when={props.takeover.kind === "update"}>
        <UpdateCard onClose={closeTakeover} />
      </Match>
      <Match when={props.takeover.kind === "whatsnew" && props.takeover}>
        {(t) => <WhatsNew from={t().from} to={t().to} onClose={closeTakeover} />}
      </Match>
    </Switch>
  );
}

function PanelTakeover(props: { takeover: Takeover }) {
  let el: HTMLDivElement | undefined;
  createPanelFit(() => el);
  return (
    <div class="panel takeover" ref={el}>
      <View takeover={props.takeover} />
    </div>
  );
}

/** In the panel window: an open view takes the panel's place, sized and shaped like it. */
export function PanelOrTakeover(props: { children: JSX.Element }) {
  return (
    <Show when={takeover()} keyed fallback={props.children}>
      {(current) => <PanelTakeover takeover={current} />}
    </Show>
  );
}

/** Over Analytics: the same views as a dialog. */
export function TakeoverDialog() {
  return (
    <Show when={takeover()} keyed>
      {(current) => (
        <div class="takeover-modal">
          <div
            class="panel takeover"
            role="dialog"
            aria-modal="true"
            aria-label={current.kind === "update" ? t("update.title") : t("whatsNew.title", { app: "Tokai" })}
          >
            <View takeover={current} />
          </div>
        </div>
      )}
    </Show>
  );
}
