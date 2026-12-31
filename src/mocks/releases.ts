import type { PublishedRelease } from "../lib/releaseNotes";

/**
 * Browser preview only: a release list as Rust's get_release_notes returns it,
 * for `?update=1` (an update waiting) and `?whatsnew=1` (the first launch after
 * one). The newest release is the running version + 1 minor, so the preview
 * always has something to update to.
 */
export function previewReleases(current: string): PublishedRelease[] {
  const [major, minor] = current.split(".").map(Number);
  const next = `${major}.${minor + 1}.0`;
  const url = (v: string) => `https://github.com/rsaz/tokai/releases/tag/v${v}`;
  return [
    {
      version: next,
      publishedAt: "2026-12-12T10:00:00Z",
      url: url(next),
      body: `## What's new in ${next}

### Features
- **Updates from inside Tokai.** When a new version is out, the version beside the **tokai** name turns into an update button. One click downloads it, checks its signature and restarts Tokai on the new version. On Linux the \`.deb\` and \`.rpm\` ask for your password; the AppImage updates in place.
- **What's new, the moment you update.** The first launch after an update walks you through what changed, one feature at a time. Skipped a few versions? You see every release since the one you had.
- **Check for updates in Settings.** Tokai checks GitHub at launch and every 6 hours. Turn it off in **Settings → Updates**, or check by hand. It reads one small public file and sends nothing.

### Fixes
- **Codex weekly limit after a reset.** The bar no longer shows last week's figure for a minute after the window rolls over.
- **Cursor plan status on Windows.** The plan name was missing when Cursor kept its sign-in encrypted.

### Docs
- A new **What's new** page on the site lists every release, so the notes are one click away.

Thanks to @jonit-dev for testing the Windows installer and to @alexbenfica for the idea (#58).

---

Install with one command: https://rsaz.github.io/tokai/#install

<!-- notes:pt-BR
## What's new in ${next}

### Features
- **Atualizações dentro do Tokai.** Quando sai uma nova versão, a versão ao lado do nome **tokai** vira um botão de atualizar. Um clique baixa, verifica a assinatura e reinicia o Tokai na nova versão. No Linux, o \`.deb\` e o \`.rpm\` pedem sua senha; o AppImage se atualiza sozinho.
- **Novidades, assim que você atualiza.** A primeira abertura depois de uma atualização mostra o que mudou, uma novidade por vez. Pulou algumas versões? Você vê todas desde a que tinha.
- **Verificar atualizações nas Configurações.** O Tokai consulta o GitHub ao abrir e a cada 6 horas. Desligue em **Configurações → Atualizações** ou verifique na hora. Ele lê um pequeno arquivo público e não envia nada.

### Fixes
- **Limite semanal do Codex depois de um reset.** A barra não mostra mais o número da semana passada por um minuto depois da virada.
- **Plano do Cursor no Windows.** O nome do plano não aparecia quando o Cursor guardava o login criptografado.

### Docs
- Uma nova página **Novidades** no site lista todas as versões.

Obrigado a @jonit-dev por testar o instalador do Windows e a @alexbenfica pela ideia (#58).
-->

<!-- notes:es
## What's new in ${next}

### Features
- **Actualizaciones dentro de Tokai.** Cuando sale una nueva versión, la versión junto al nombre **tokai** se convierte en un botón de actualizar. Un clic la descarga, comprueba su firma y reinicia Tokai en la nueva versión. En Linux, el \`.deb\` y el \`.rpm\` piden tu contraseña; el AppImage se actualiza solo.
- **Novedades, nada más actualizar.** La primera vez que se abre después de una actualización te enseña lo que cambió, una novedad cada vez. ¿Te saltaste algunas versiones? Ves todas desde la que tenías.
- **Buscar actualizaciones en Ajustes.** Tokai consulta GitHub al abrirse y cada 6 horas. Desactívalo en **Ajustes → Actualizaciones** o compruébalo a mano. Lee un pequeño archivo público y no envía nada.

### Fixes
- **Límite semanal de Codex después de un reinicio.** La barra ya no muestra la cifra de la semana pasada durante un minuto tras el cambio.
- **Plan de Cursor en Windows.** Faltaba el nombre del plan cuando Cursor guardaba el inicio de sesión cifrado.

### Docs
- Una nueva página de **Novedades** en el sitio reúne todas las versiones.

Gracias a @jonit-dev por probar el instalador de Windows y a @alexbenfica por la idea (#58).
-->`,
    },
    {
      version: current,
      publishedAt: "2026-12-10T10:00:00Z",
      url: url(current),
      body: `## What's new in ${current}

### Features
- **A usage ring per tool in the tray (opt-in).** Turn on **A ring per tool** in **Settings → Tray and startup** and each tool you have gets its own tray icon in place of the Tokai icon. The ring is the tool's weekly limit in the color of its bar in the panel.
- **"Limit reached" on the All tab.** A tool that cannot be used right now says so beside its name; hover it for which limit and when it comes back.
- **Cursor on All Sources in Analytics → Live.** Grok Bot weekly is drawn on the weekly chart, and the monthly limits are named under it with their percent.

### Fixes
- **Linux: the tray icon comes back.** Switching **Show Tokai in the tray** off and on brings the icon back without a restart.
- **Tray menu actions run once.** A click in the tray menu could run twice after the icon was switched off and on.

Thanks to @jonit-dev for building the tray rings and the hover card (#43).`,
    },
  ];
}
