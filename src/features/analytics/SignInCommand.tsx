import { createCopy } from "../../lib/fixPrompts";
import { t } from "../../lib/i18n";
import { afterSignIn, type ProviderSource, SIGN_IN_COMMANDS } from "../../lib/setupSteps";
import "../../styles/sign-in-command.css";

/** The tool's sign-in command, ready to copy into a terminal (issue 170). Tokai never runs it. */
export default function SignInCommand(props: { source: ProviderSource }) {
  const { copied, copy } = createCopy();
  const command = () => SIGN_IN_COMMANDS[props.source];
  return (
    <div class="sign-in-cmd">
      <div class="sign-in-cmd__row">
        <code class="sign-in-cmd__code">{command()}</code>
        <button
          type="button"
          class="sign-in-cmd__copy"
          aria-label={t("copy.of", { command: command() })}
          onClick={() => void copy("command", command())}
        >
          {t(copied("command") ? "share.copied" : "copy.copy")}
        </button>
      </div>
      <p class="sign-in-cmd__after">{afterSignIn(props.source)}</p>
    </div>
  );
}
