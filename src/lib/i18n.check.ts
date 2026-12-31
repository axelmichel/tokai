/**
 * Self-check for the texts and languages. Run: `node --import tsx src/lib/i18n.check.ts`.
 */
import {
  checkText,
  detailText,
  english,
  labelText,
  placeText,
  readText,
  t,
  tAround,
  toldText,
  whyText,
} from "./i18n.ts";
import { setLanguage } from "./language.ts";

const failures: string[] = [];
const same = (got: string, want: string) => void (got === want || failures.push(`"${got}", not "${want}"`));

// English gives back exactly what Rust wrote.
const written = [
  "1 · expires in 24d 6h",
  "2 available",
  "$41.20 this month",
  "$3.10 spent this month",
  "$3.10 / $200 this month",
  "$200 included this month",
  "$8.00 this cycle",
  "125 credits · $5.00",
  "20 / 100 credits",
  "resets in 5d 17h",
  "Pooled, on-demand off",
  "Unlimited",
  "$12.40 / $50.00",
  "Console spend unavailable: the key was refused",
];
for (const detail of written) same(detailText(detail), detail);
const names = [
  "Weekly · all models",
  "Fable weekly",
  "5-hour limit",
  "3-day limit",
  "GPT 5 Codex Spark · 5-hour",
  "Team",
];
for (const name of names) same(labelText(name), name);

for (const text of ["CLAUDE_CODE_SUBAGENT_MODEL is sonnet: ok.", "246 lines", "unset (model max)"]) {
  same(checkText(text), text);
}
for (const note of ["12 conversations read", "3 pi sessions read"]) same(readText(note), note);

setLanguage("pt-BR");
same(detailText("1 · expires in 24d 6h"), "1 · expira em 24d 6h");
same(detailText("$3.10 spent this month"), "$3.10 gastos neste mês");
same(detailText("$41.20 this month"), "$41.20 neste mês");
same(detailText("125 credits · $5.00"), "125 créditos · $5.00");
same(detailText("$12.40 / $50.00"), "$12.40 / $50.00");
same(labelText("Limit resets"), "Resets de limite");
same(labelText("Fable weekly"), "Fable semanal");
same(labelText("5-hour limit"), "Limite de 5 horas");
same(labelText("Weekly · all models"), "Semanal · todos");
same(labelText("GPT 5 Codex Spark · 5-hour"), "GPT 5 Codex Spark · 5 horas");
same(labelText("A new model"), "A new model");

same(whyText("Cursor did not answer in time."), "Cursor não respondeu a tempo.");
same(
  whyText("Claude usage is not available. No connection to Claude: api.anthropic.com could not be reached."),
  "O uso do Claude não está disponível. Sem conexão com Claude: não foi possível acessar api.anthropic.com.",
);
same(whyText("parse auth.json: expected value"), "parse auth.json: expected value");

same(toldText("Tokai replaces itself and restarts."), "O Tokai se substitui e reinicia.");
same(toldText("The update failed: HTTP 502"), "A atualização falhou: HTTP 502");
same(toldText("ntfy answered HTTP 502."), "ntfy respondeu HTTP 502.");
same(
  toldText("ntfy server: needs to be a full URL, such as https://ntfy.sh."),
  "Servidor ntfy: precisa ser uma URL completa, como https://ntfy.sh.",
);
same(toldText("Permission denied (os error 13)"), "Permission denied (os error 13)");
same(tAround("whatsNew.running", "app", { version: "1.2.3" }).join("|"), "| 1.2.3 está em uso.");

setLanguage("es");
same(checkText("246 lines"), "246 líneas");
same(checkText("unset (model max)"), "sin definir (máximo del modelo)");
same(checkText("CLAUDE_CODE_SUBAGENT_MODEL is sonnet: ok."), "CLAUDE_CODE_SUBAGENT_MODEL es sonnet: ok.");
same(readText("12 conversations read, 3 pi sessions read"), "12 conversaciones leídas, 3 sesiones de pi leídas");
same(readText("a note nobody translated, 12"), "a note nobody translated, 12");
same(placeText("Antigravity app or IDE"), "App o IDE de Antigravity");
// What goes to an agent or to GitHub stays English in every language.
same(english("check.lines", { count: 246 }), "246 lines");
same(detailText("2 · expires in 9d 3h"), "2 · vence en 9d 3h");
same(t("useFirst.next", { tool: "Codex" }), "Siguiente: Codex");

if (failures.length) throw new Error(`i18n checks failed:\n${failures.join("\n")}`);
console.log("i18n checks passed");
