/** Official-style brand marks (Simple Icons Claude/OpenAI; Cursor site mark; OpenCode and Antigravity redrawn). */

export function ChartIcon() {
  return (
    <svg viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <rect x="2.5" y="8" width="2.4" height="5.5" rx="1" fill="currentColor" />
      <rect x="6.8" y="4.5" width="2.4" height="9" rx="1" fill="currentColor" />
      <rect x="11.1" y="6.5" width="2.4" height="7" rx="1" fill="currentColor" />
    </svg>
  );
}

export function BackIcon() {
  return (
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path
        d="M10 3.5 5.5 8l4.5 4.5"
        fill="none"
        stroke="currentColor"
        stroke-width="1.6"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
    </svg>
  );
}

export function PinIcon() {
  return (
    <svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
      <g transform="rotate(-32 8 8.3)">
        <rect x="2.7" y="2.05" width="10.6" height="3.05" rx="1.52" />
        <path d="M5.35 4.95h5.3l-.85 2.15c-.12.3-.4.5-.72.5H6.92c-.32 0-.6-.2-.72-.5L5.35 4.95Z" />
        <path d="M7.28 7.5h1.44l-.28 6.15a.44.44 0 0 1-.88 0L7.28 7.5Z" />
      </g>
    </svg>
  );
}

/** A window with a side column: opens the Analytics sidebar in a narrow window. */
export function SidebarIcon() {
  return (
    <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
      <rect x="2.25" y="2.75" width="11.5" height="10.5" rx="2" />
      <path d="M6.25 2.75v10.5" />
    </svg>
  );
}

/** Four tiles: the layout edit mode of Analytics. */
export function LayoutIcon() {
  return (
    <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
      <rect x="2.25" y="2.25" width="5" height="6.5" rx="1.2" />
      <rect x="8.75" y="2.25" width="5" height="3.5" rx="1.2" />
      <rect x="8.75" y="7.25" width="5" height="6.5" rx="1.2" />
      <rect x="2.25" y="10.25" width="5" height="3.5" rx="1.2" />
    </svg>
  );
}

export function CloseIcon() {
  return (
    <svg viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path d="M4.2 4.2 11.8 11.8" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
      <path d="M11.8 4.2 4.2 11.8" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
    </svg>
  );
}

export function RefreshIcon() {
  return (
    <svg viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path d="M13.2 8a5.2 5.2 0 1 1-1.45-3.55" stroke="currentColor" stroke-width="1.55" stroke-linecap="round" />
      <path
        d="M13.35 3.4v3.1h-3.1"
        stroke="currentColor"
        stroke-width="1.55"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
    </svg>
  );
}

export function ExternalIcon() {
  return (
    <svg viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <rect x="2.75" y="4.25" width="9" height="9" rx="1.6" stroke="currentColor" stroke-width="1.4" />
      <path d="M7 3h6v6" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
      <path d="M13 3 7.5 8.5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
    </svg>
  );
}

export function GlobeIcon() {
  return (
    <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3" aria-hidden="true">
      <circle cx="8" cy="8" r="5.75" />
      <ellipse cx="8" cy="8" rx="2.5" ry="5.75" />
      <path d="M2.25 8h11.5" />
    </svg>
  );
}

/** Tool marks as SVG path data, shared by the icons below and the tray rings (canvas). */
export const LOGOS = {
  claude: {
    box: 24,
    evenodd: false,
    d: "m4.7144 15.9555 4.7174-2.6471.079-.2307-.079-.1275h-.2307l-.7893-.0486-2.6956-.0729-2.3375-.0971-2.2646-.1214-.5707-.1215-.5343-.7042.0546-.3522.4797-.3218.686.0608 1.5179.1032 2.2767.1578 1.6514.0972 2.4468.255h.3886l.0546-.1579-.1336-.0971-.1032-.0972L6.973 9.8356l-2.55-1.6879-1.3356-.9714-.7225-.4918-.3643-.4614-.1578-1.0078.6557-.7225.8803.0607.2246.0607.8925.686 1.9064 1.4754 2.4893 1.8336.3643.3035.1457-.1032.0182-.0728-.164-.2733-1.3539-2.4467-1.445-2.4893-.6435-1.032-.17-.6194c-.0607-.255-.1032-.4674-.1032-.7285L6.287.1335 6.6997 0l.9957.1336.419.3642.6192 1.4147 1.0018 2.2282 1.5543 3.0296.4553.8985.2429.8318.091.255h.1579v-.1457l.1275-1.706.2368-2.0947.2307-2.6957.0789-.7589.3764-.9107.7468-.4918.5828.2793.4797.686-.0668.4433-.2853 1.8517-.5586 2.9021-.3643 1.9429h.2125l.2429-.2429.9835-1.3053 1.6514-2.0643.7286-.8196.85-.9046.5464-.4311h1.0321l.759 1.1293-.34 1.1657-1.0625 1.3478-.8804 1.1414-1.2628 1.7-.7893 1.36.0729.1093.1882-.0183 2.8535-.607 1.5421-.2794 1.8396-.3157.8318.3886.091.3946-.3278.8075-1.967.4857-2.3072.4614-3.4364.8136-.0425.0304.0486.0607 1.5482.1457.6618.0364h1.621l3.0175.2247.7892.522.4736.6376-.079.4857-1.2142.6193-1.6393-.3886-3.825-.9107-1.3113-.3279h-.1822v.1093l1.0929 1.0686 2.0035 1.8092 2.5075 2.3314.1275.5768-.3218.4554-.34-.0486-2.2039-1.6575-.85-.7468-1.9246-1.621h-.1275v.17l.4432.6496 2.3436 3.5214.1214 1.0807-.17.3521-.6071.2125-.6679-.1214-1.3721-1.9246L14.38 17.959l-1.1414-1.9428-.1397.079-.674 7.2552-.3156.3703-.7286.2793-.6071-.4614-.3218-.7468.3218-1.4753.3886-1.9246.3157-1.53.2853-1.9004.17-.6314-.0121-.0425-.1397.0182-1.4328 1.9672-2.1796 2.9446-1.7243 1.8456-.4128.164-.7164-.3704.0667-.6618.4008-.5889 2.386-3.0357 1.4389-1.882.929-1.0868-.0062-.1579h-.0546l-6.3385 4.1164-1.1293.1457-.4857-.4554.0608-.7467.2307-.2429 1.9064-1.3114Z",
  },
  codex: {
    box: 24,
    evenodd: false,
    d: "M22.2819 9.8211a5.9847 5.9847 0 0 0-.5157-4.9108 6.0462 6.0462 0 0 0-6.5098-2.9A6.0651 6.0651 0 0 0 4.9807 4.1818a5.9847 5.9847 0 0 0-3.9977 2.9 6.0462 6.0462 0 0 0 .7427 7.0966 5.98 5.98 0 0 0 .511 4.9107 6.051 6.051 0 0 0 6.5146 2.9001A5.9847 5.9847 0 0 0 13.2599 24a6.0557 6.0557 0 0 0 5.7718-4.2058 5.9894 5.9894 0 0 0 3.9977-2.9001 6.0557 6.0557 0 0 0-.7475-7.0729zm-9.022 12.6081a4.4755 4.4755 0 0 1-2.8764-1.0408l.1419-.0804 4.7783-2.7582a.7948.7948 0 0 0 .3927-.6813v-6.7369l2.02 1.1686a.071.071 0 0 1 .038.052v5.5826a4.504 4.504 0 0 1-4.4945 4.4944zm-9.6607-4.1254a4.4708 4.4708 0 0 1-.5346-3.0137l.142.0852 4.783 2.7582a.7712.7712 0 0 0 .7806 0l5.8428-3.3685v2.3324a.0804.0804 0 0 1-.0332.0615L9.74 19.9502a4.4992 4.4992 0 0 1-6.1408-1.6464zM2.3408 7.8956a4.485 4.485 0 0 1 2.3655-1.9728V11.6a.7664.7664 0 0 0 .3879.6765l5.8144 3.3543-2.0201 1.1685a.0757.0757 0 0 1-.071 0l-4.8303-2.7865A4.504 4.504 0 0 1 2.3408 7.872zm16.5963 3.8558L13.1038 8.364 15.1192 7.2a.0757.0757 0 0 1 .071 0l4.8303 2.7913a4.4944 4.4944 0 0 1-.6765 8.1042v-5.6772a.79.79 0 0 0-.407-.667zm2.0107-3.0231l-.142-.0852-4.7735-2.7818a.7759.7759 0 0 0-.7854 0L9.409 9.2297V6.8974a.0662.0662 0 0 1 .0284-.0615l4.8303-2.7866a4.4992 4.4992 0 0 1 6.6802 4.66zM8.3065 12.863l-2.02-1.1638a.0804.0804 0 0 1-.038-.0567V6.0742a4.4992 4.4992 0 0 1 7.3757-3.4537l-.142.0805L8.704 5.459a.7948.7948 0 0 0-.3927.6813zm1.0976-2.3654l2.602-1.4998 2.6069 1.4998v2.9994l-2.5974 1.4997-2.6067-1.4997Z",
  },
  cursor: {
    box: 512,
    evenodd: false,
    d: "m415.035 156.35-151.503-87.4695c-4.865-2.8094-10.868-2.8094-15.733 0l-151.4969 87.4695c-4.0897 2.362-6.6146 6.729-6.6146 11.459v176.383c0 4.73 2.5249 9.097 6.6146 11.458l151.5039 87.47c4.865 2.809 10.868 2.809 15.733 0l151.504-87.47c4.089-2.361 6.614-6.728 6.614-11.458v-176.383c0-4.73-2.525-9.097-6.614-11.459zm-9.516 18.528-146.255 253.32c-.988 1.707-3.599 1.01-3.599-.967v-165.872c0-3.314-1.771-6.379-4.644-8.044l-143.645-82.932c-1.707-.988-1.01-3.599.968-3.599h292.509c4.154 0 6.75 4.503 4.673 8.101h-.007z",
  },
  opencode: { box: 24, evenodd: true, d: "M3 2h18v20H3V2Zm4 4v12h10V6H7Z" },
  agy: { box: 24, evenodd: true, d: "M12 2.5 2.5 21.5h4.3l1.6-3.4h7.2l1.6 3.4h4.3L12 2.5Zm0 8.2 2.3 4.9H9.7l2.3-4.9Z" },
} as const;

/** Claude / Anthropic spark (Simple Icons). */
export function ClaudeIcon() {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <path fill="currentColor" d={LOGOS.claude.d} />
    </svg>
  );
}

/** OpenAI blossom (Simple Icons); used for Codex. */
export function CodexIcon() {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <path fill="currentColor" d={LOGOS.codex.d} />
    </svg>
  );
}

/** Cursor cube mark (from cursor.com favicon). */
export function CursorIcon() {
  return (
    <svg viewBox="0 0 512 512" aria-hidden="true">
      <path fill="currentColor" d={LOGOS.cursor.d} />
    </svg>
  );
}

/** OpenCode mark: a framed block, after the terminal logo. */
export function OpenCodeIcon() {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <path fill="currentColor" fill-rule="evenodd" d={LOGOS.opencode.d} />
      <rect x="9" y="12" width="6" height="6" fill="currentColor" opacity="0.5" />
    </svg>
  );
}

/** Antigravity mark: an arch with a cut-out counter, used for agy. */
export function AgyIcon() {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <path fill="currentColor" fill-rule="evenodd" d={LOGOS.agy.d} />
    </svg>
  );
}

const MARKS = { claude: ClaudeIcon, codex: CodexIcon, cursor: CursorIcon, opencode: OpenCodeIcon, agy: AgyIcon };

/** A tool's bare mark, colored by its parent (the panel tabs). Nothing for an unknown tool. */
export function ToolIcon(props: { source: string }) {
  const Mark = MARKS[props.source as keyof typeof MARKS];
  return Mark ? <Mark /> : null;
}

export function ModelMark(props: { source: string }) {
  if (props.source === "claude") {
    return (
      <span class="brand-mark brand-mark--claude" title="Claude">
        <ClaudeIcon />
      </span>
    );
  }
  if (props.source === "cursor") {
    return (
      <span class="brand-mark brand-mark--cursor" title="Cursor">
        <CursorIcon />
      </span>
    );
  }
  if (props.source === "opencode") {
    return (
      <span class="brand-mark brand-mark--opencode" title="OpenCode">
        <OpenCodeIcon />
      </span>
    );
  }
  if (props.source === "agy") {
    return (
      <span class="brand-mark brand-mark--agy" title="Antigravity">
        <AgyIcon />
      </span>
    );
  }
  return (
    <span class="brand-mark brand-mark--codex" title="Codex / OpenAI">
      <CodexIcon />
    </span>
  );
}

/** Three linked dots: sharing. */
export function ShareIcon() {
  return (
    <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
      <circle cx="12" cy="3.5" r="1.75" />
      <circle cx="4" cy="8" r="1.75" />
      <circle cx="12" cy="12.5" r="1.75" />
      <path d="m5.55 7.1 4.9-2.7M5.55 8.9l4.9 2.7" />
    </svg>
  );
}
