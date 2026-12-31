/** Settings for the All tab's "Use … now" line, saved on this computer. */

/** The All tab's "Use … now" line (on), and cards sorted by it (off). */
export type UseFirstPrefs = { hint: boolean; sort: boolean };

const USE_FIRST_KEY = "tokai.useFirst.v1";
const USE_FIRST_DEFAULT: UseFirstPrefs = { hint: true, sort: false };

export function readUseFirst(): UseFirstPrefs {
  try {
    const raw = JSON.parse(localStorage.getItem(USE_FIRST_KEY) ?? "null") as Partial<UseFirstPrefs> | null;
    return {
      hint: typeof raw?.hint === "boolean" ? raw.hint : USE_FIRST_DEFAULT.hint,
      sort: typeof raw?.sort === "boolean" ? raw.sort : USE_FIRST_DEFAULT.sort,
    };
  } catch {
    return { ...USE_FIRST_DEFAULT };
  }
}

export function storeUseFirst(prefs: UseFirstPrefs): void {
  try {
    localStorage.setItem(USE_FIRST_KEY, JSON.stringify(prefs));
  } catch {
    // ignore quota / private mode
  }
}
