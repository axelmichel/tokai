/** The interface language: English until the user picks another one (issue 169). Saved on this computer. */
import { createSignal } from "solid-js";

export const LANGUAGES = [
  { id: "en", short: "EN", name: "English" },
  { id: "pt-BR", short: "PT", name: "Português (Brasil)" },
  { id: "es", short: "ES", name: "Español" },
] as const;

export type Language = (typeof LANGUAGES)[number]["id"];

const KEY = "tokai.language";

function saved(): Language | null {
  try {
    const id = localStorage.getItem(KEY);
    return LANGUAGES.find((l) => l.id === id)?.id ?? null;
  } catch {
    return null;
  }
}

const [chosen, setChosen] = createSignal<Language | null>(saved());

export const language = (): Language => chosen() ?? "en";

/** How dates are written: the chosen language's way, or the system's while Tokai is in English. */
export const dateLocale = (): string | undefined => (language() === "en" ? undefined : language());

/** A number with `digits` decimals, written the chosen language's way ("12.9", "12,9"). */
export const decimal = (n: number, digits: number): string =>
  n.toFixed(digits).replace(".", (1.1).toLocaleString(language())[1]);

/** The page says which language it is in, for screen readers and hyphenation. */
const markPage = () => {
  if (typeof document !== "undefined") document.documentElement.lang = language();
};
markPage();

export function setLanguage(id: Language): void {
  setChosen(id);
  markPage();
  try {
    localStorage.setItem(KEY, id);
  } catch {
    // Storage blocked: the choice lasts until Tokai closes.
  }
}

/** The system's language, when Tokai speaks it and nobody has chosen one yet: what the panel offers once. */
export function offeredLanguage(system = navigator.language, answered = chosen() !== null): Language | null {
  if (answered) return null;
  const base = system.toLowerCase().split("-")[0];
  return LANGUAGES.find((l) => l.id !== "en" && l.id.toLowerCase().split("-")[0] === base)?.id ?? null;
}
