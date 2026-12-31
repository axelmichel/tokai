import { type TextKey, tAround } from "../../lib/i18n";

/** The texts that name Tokai and a version. */
export type BrandedText = Extract<
  TextKey,
  `update.titleOf.${string}` | "update.current.sub" | "whatsNew.running" | "whatsNew.title"
>;

/** A sentence with Tokai's name in its own lettering: "tokai 1.17.0 is ready". */
export function Branded(props: { text: BrandedText; version?: string }) {
  const parts = () => tAround(props.text, "app", { version: props.version ?? "" });
  return (
    <>
      {parts()[0]}
      <span class="wn-wordmark">tokai</span>
      {parts()[1]}
    </>
  );
}
