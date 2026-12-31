import { createResource, createSignal, For, type JSX, Show } from "solid-js";
import { type AlertSettings, getAlertSettings, sendTestNotification, setAlertSettings } from "../../lib/alerts";
import { type TextKey, t } from "../../lib/i18n";
import { latestSave } from "../../lib/latestSave";
import { isBrowserPreview } from "../../lib/usage";
import PhoneChannels from "./PhoneChannels";
import { Setting, SettingsGroup, SettingsSection, SwitchSetting } from "./Setting";

const THRESHOLDS = [50, 60, 70, 75, 80, 85, 90, 95];
const LEADS = [60, 360, 1440, 4320, 10080];
const FEED_LEADS = [15, 30, 60, 180, 1440];

/** "15 minutes", "1 hour", "3 days" for a lead time in minutes. */
function leadText(mins: number): string {
  if (mins < 60) return t("unit.minutes", { count: mins });
  if (mins < 1440) return mins === 60 ? t("unit.hour") : t("unit.hours", { count: mins / 60 });
  return mins === 1440 ? t("unit.day") : t("unit.days", { count: mins / 1440 });
}

type Toggle =
  | "limitAlerts"
  | "windowReset"
  | "newBankedReset"
  | "expiryReminder"
  | "sessionSpike"
  | "feedAnnouncements"
  | "feedUpcoming";

/**
 * Settings → Notifications: the master switch first, then each kind of alert under
 * its heading (limits, limit resets, vendor announcements), the phone channels and
 * a test. Rust decides the alerts (`alerts.rs`); this reads and saves the settings.
 */
export default function NotificationsSection() {
  const [loaded] = createResource(getAlertSettings);
  const [override, setOverride] = createSignal<AlertSettings | null>(null);
  const [note, setNote] = createSignal("");
  let saving: Promise<unknown> = Promise.resolve();
  const settings = () => override() ?? loaded();

  // Saves in order; a failed save shows what is really saved again.
  const save = latestSave(setAlertSettings, setOverride, (err) => setNote(t("set.saveFailed", { error: String(err) })));

  async function update(patch: Partial<AlertSettings>) {
    const current = settings();
    if (!current) return;
    saving = save({ ...current, ...patch }, current);
    await saving;
  }

  async function test() {
    setNote("");
    try {
      await sendTestNotification();
      setNote(t(isBrowserPreview ? "notify.test.preview" : "notify.test.sent"));
    } catch (err) {
      setNote(t("set.sendFailed", { error: String(err) }));
    }
  }

  return (
    <SettingsSection id="notifications" title={t("set.title.notifications")} find="find.notifications">
      <Show when={settings()}>
        {(s) => {
          const off = () => !s().enabled;
          const toggle = (key: Toggle, id: string, find?: TextKey) => (
            <SwitchSetting
              id={id}
              label={t(`notify.${key}`)}
              find={find}
              hint={t(`notify.${key}.hint`)}
              on={s()[key]}
              onToggle={() => void update({ [key]: !s()[key] })}
            />
          );
          const choice = (
            id: string,
            name: "threshold" | "expiryLead" | "feedLead",
            dim: () => boolean,
            value: () => number,
            options: () => JSX.Element,
            pick: (n: number) => void,
          ) => (
            <Setting label={t(`notify.${name}`)} labelFor={id} hint={t(`notify.${name}.hint`)} dim={dim()}>
              <select
                id={id}
                class="theme-picker__select"
                disabled={dim()}
                value={String(value())}
                onChange={(e) => pick(Number(e.currentTarget.value))}
              >
                {options()}
              </select>
            </Setting>
          );
          return (
            <>
              <SwitchSetting
                id="alerts-master"
                label={t("notify.master")}
                find="find.master"
                hint={t("notify.master.hint")}
                on={s().enabled}
                onToggle={() => void update({ enabled: !s().enabled })}
              />

              <SettingsGroup title={t("notify.limits")} dim={off()}>
                {toggle("limitAlerts", "alerts-limit", "find.limitAlerts")}
                {choice(
                  "alerts-threshold",
                  "threshold",
                  () => !s().limitAlerts,
                  () => s().thresholdPercent,
                  () => (
                    <For
                      each={
                        THRESHOLDS.includes(s().thresholdPercent)
                          ? THRESHOLDS
                          : [...THRESHOLDS, s().thresholdPercent].sort((a, b) => a - b)
                      }
                    >
                      {(level) => <option value={level}>{level}%</option>}
                    </For>
                  ),
                  (n) => void update({ thresholdPercent: n }),
                )}
                {toggle("sessionSpike", "alerts-spike", "find.sessionSpike")}
              </SettingsGroup>

              <SettingsGroup title={t("notify.resets")} find="find.resets" dim={off()}>
                {toggle("windowReset", "alerts-window")}
                {toggle("newBankedReset", "alerts-new")}
                {toggle("expiryReminder", "alerts-expiry")}
                {choice(
                  "alerts-lead",
                  "expiryLead",
                  () => !s().expiryReminder,
                  () => s().expiryLeadMins,
                  () => (
                    <For each={LEADS}>{(mins) => <option value={mins}>{leadText(mins)}</option>}</For>
                  ),
                  (n) => void update({ expiryLeadMins: n }),
                )}
              </SettingsGroup>

              <SettingsGroup title={t("notify.vendor")} find="find.vendor" dim={off()}>
                {toggle("feedAnnouncements", "alerts-feed-new")}
                {toggle("feedUpcoming", "alerts-feed-soon")}
                {choice(
                  "alerts-feed-lead",
                  "feedLead",
                  () => !s().feedUpcoming,
                  () => s().feedLeadMins,
                  () => (
                    <For each={FEED_LEADS}>{(mins) => <option value={mins}>{leadText(mins)}</option>}</For>
                  ),
                  (n) => void update({ feedLeadMins: n }),
                )}
              </SettingsGroup>

              <PhoneChannels settings={s()} update={update} saved={() => saving} dim={off()} />

              <SettingsGroup title={t("notify.tryIt")}>
                <Setting label={t("notify.test")} find="find.test" hint={note() || t("notify.test.hint")}>
                  <button type="button" class="analytics__back" onClick={() => void test()}>
                    {t("notify.test.send")}
                  </button>
                </Setting>
              </SettingsGroup>
            </>
          );
        }}
      </Show>
    </SettingsSection>
  );
}
