import { createSignal, Show } from "solid-js";
import { type AlertSettings, type PushChannel, sendTestPush } from "../../lib/alerts";
import { t, toldText } from "../../lib/i18n";
import { isBrowserPreview } from "../../lib/usage";
import { Setting, SettingsGroup, SwitchSetting } from "./Setting";

type Text = "ntfyServer" | "ntfyTopic" | "ntfyToken" | "telegramBotToken" | "telegramChatId";

/** A field's name; its texts are `phone.<field>` and `phone.<field>.hint`. */
type PhoneField = "topic" | "server" | "token" | "bot" | "chat";

/** Settings → Notifications → On your phone: ntfy and Telegram, each with its fields and a test. */
export default function PhoneChannels(props: {
  settings: AlertSettings;
  update: (patch: Partial<AlertSettings>) => Promise<void>;
  /** Resolves once the last save is done: a field saves when it loses focus, which is the test click. */
  saved: () => Promise<unknown>;
  dim: boolean;
}) {
  const [notes, setNotes] = createSignal<Record<PushChannel, string>>({ ntfy: "", telegram: "" });

  async function test(channel: PushChannel) {
    const say = (text: string) => setNotes((n) => ({ ...n, [channel]: text }));
    say(t("phone.sending"));
    try {
      await props.saved();
      await sendTestPush(channel);
      say(t(isBrowserPreview ? "phone.preview" : "phone.sent"));
    } catch (err) {
      say(t("set.sendFailed", { error: toldText(String(err)) }));
    }
  }

  const field = (key: Text, id: string, name: PhoneField, secret = false, placeholder = "") => (
    <Setting label={t(`phone.${name}`)} labelFor={id} hint={t(`phone.${name}.hint`)}>
      <input
        id={id}
        class="theme-picker__select setting__input"
        type={secret ? "password" : "text"}
        autocomplete="off"
        spellcheck={false}
        placeholder={placeholder}
        value={props.settings[key] ?? ""}
        onChange={(e) => void props.update({ [key]: e.currentTarget.value.trim() })}
      />
    </Setting>
  );

  const testRow = (channel: PushChannel, label: string) => (
    <Setting label={t("phone.test", { channel: label })} hint={notes()[channel] || t("phone.test.hint")} live>
      <button type="button" class="analytics__back" onClick={() => void test(channel)}>
        {t("phone.test.send", { channel: label })}
      </button>
    </Setting>
  );

  return (
    <SettingsGroup title={t("phone.title")} find="find.phone" dim={props.dim}>
      <SwitchSetting
        id="alerts-ntfy"
        label="ntfy"
        find="find.ntfy"
        hint={t("phone.ntfy.hint")}
        on={props.settings.ntfyEnabled}
        onToggle={() => void props.update({ ntfyEnabled: !props.settings.ntfyEnabled })}
      />
      <Show when={props.settings.ntfyEnabled}>
        {field("ntfyTopic", "alerts-ntfy-topic", "topic", false, "my-tokai-alerts")}
        {field("ntfyServer", "alerts-ntfy-server", "server", false, "https://ntfy.sh")}
        {field("ntfyToken", "alerts-ntfy-token", "token", true)}
        {testRow("ntfy", "ntfy")}
      </Show>
      <SwitchSetting
        id="alerts-telegram"
        label="Telegram"
        find="find.telegram"
        hint={t("phone.telegram.hint")}
        on={props.settings.telegramEnabled}
        onToggle={() => void props.update({ telegramEnabled: !props.settings.telegramEnabled })}
      />
      <Show when={props.settings.telegramEnabled}>
        {field("telegramBotToken", "alerts-telegram-token", "bot", true)}
        {field("telegramChatId", "alerts-telegram-chat", "chat", false, "123456789")}
        {testRow("telegram", "Telegram")}
      </Show>
    </SettingsGroup>
  );
}
