/**
 * What Analytics' Share Tokai copies (issue 148): the install page, a message for a chat, and a
 * prompt for a coding agent. Text only: nothing is sent or opened, and the link carries no
 * tracking. The install page picks the recipient's system, so nothing here names one.
 */

import { t } from "./i18n.ts";

export const INSTALL_URL = "https://rsaz.github.io/tokai/#install";

export type ShareItem = { key: string; label: string; hint: string; text: string };

export function shareItems(): ShareItem[] {
  return [
    { key: "link", label: t("share.link"), hint: t("share.linkHint"), text: INSTALL_URL },
    {
      key: "message",
      label: t("share.message"),
      hint: t("share.messageHint"),
      text: t("share.messageText", { url: INSTALL_URL }),
    },
    {
      key: "prompt",
      label: t("share.prompt"),
      hint: t("share.promptHint"),
      text: t("share.promptText", { url: INSTALL_URL }),
    },
  ];
}
