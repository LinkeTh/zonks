// Palettes as in the Iced version, modelled on Sniffnet: each variant is a
// background, an accent and a body text color (plus secondary, highlight and
// alert colors); every surface is derived from them. Applied as CSS variables.

type Rgb = [number, number, number];

interface Variant {
  background: number;
  accent: number;
  secondary: number;
  starred: number;
  text: number;
  danger: number;
}

const NIGHT_RED = 0xff6666;
const DAY_RED = 0xb30000;

const LEGACY_PALETTES: Record<string, { label: string; theme: string; night: Variant; day: Variant }> = {
  Yeti: {
    label: "Yeti", theme: "yeti",
    night: { background: 0x282828, accent: 0xb35900, secondary: 0x0059b3, starred: 0xf5c127, text: 0xffffff, danger: NIGHT_RED },
    day: { background: 0xffffff, accent: 0x0059b3, secondary: 0xb35900, starred: 0xd7a313, text: 0x000000, danger: DAY_RED },
  },
  Nord: {
    label: "Nord", theme: "nord",
    night: { background: 0x2e3440, accent: 0x88c0d0, secondary: 0xb48ead, starred: 0xebcb8b, text: 0xd8dee9, danger: NIGHT_RED },
    day: { background: 0xeceff4, accent: 0x5e81ac, secondary: 0xb48ead, starred: 0xd08770, text: 0x2e3440, danger: DAY_RED },
  },
  Dracula: {
    label: "Dracula", theme: "dracula",
    night: { background: 0x282a36, accent: 0xff79c6, secondary: 0x8be9fd, starred: 0xf1fa8c, text: 0xf8f8f2, danger: NIGHT_RED },
    day: { background: 0xf8f8f2, accent: 0x9f1670, secondary: 0x005d6f, starred: 0xffb86c, text: 0x282a36, danger: DAY_RED },
  },
  TokyoNight: {
    label: "Tokyo Night", theme: "tokyo-night",
    night: { background: 0x1a1b26, accent: 0x7aa2f7, secondary: 0xbb9af7, starred: 0xe0af68, text: 0xc0caf5, danger: 0xf7768e },
    day: { background: 0xe1e2e7, accent: 0x2e7de9, secondary: 0x9854f1, starred: 0x8c6c3e, text: 0x3760bf, danger: 0xf52a65 },
  },
  Catppuccin: {
    label: "Catppuccin", theme: "catppuccin",
    night: { background: 0x1e1e2e, accent: 0xcba6f7, secondary: 0x89b4fa, starred: 0xf9e2af, text: 0xcdd6f4, danger: 0xf38ba8 },
    day: { background: 0xeff1f5, accent: 0x8839ef, secondary: 0x1e66f5, starred: 0xdf8e1d, text: 0x4c4f69, danger: 0xd20f39 },
  },
  Hornet: {
    label: "Hornet", theme: "hornet",
    night: { background: 0x161a20, accent: 0xf8c500, secondary: 0x58a6ff, starred: 0xfce383, text: 0xe6e9ef, danger: 0xf85149 },
    day: { background: 0xffffff, accent: 0x8a6c00, secondary: 0x0969da, starred: 0xb38d00, text: 0x000000, danger: 0xcf222e },
  },
  Phosphor: {
    label: "Phosphor", theme: "phosphor",
    night: { background: 0x0b100c, accent: 0x33ff66, secondary: 0x33ddff, starred: 0xffb000, text: 0x7dffa0, danger: 0xff5c5c },
    day: { background: 0xf4f8f0, accent: 0x13702c, secondary: 0x00687f, starred: 0x946300, text: 0x0a3317, danger: 0xb3261e },
  },
};

/** Syntax colors of the Mermaid highlighter, night and day. */
const TOKENS: Record<string, [Rgb, Rgb]> = {
  keyword: [[155, 173, 255], [86, 61, 180]],
  name: [[112, 207, 220], [0, 105, 125]],
  string: [[179, 211, 143], [54, 112, 39]],
  comment: [[132, 143, 160], [105, 115, 125]],
  operator: [[255, 188, 115], [155, 76, 12]],
  number: [[234, 168, 205], [160, 45, 100]],
  type: [[235, 207, 137], [132, 93, 12]],
  punctuation: [[170, 183, 204], [100, 110, 130]],
  meta: [[201, 157, 235], [119, 61, 152]],
};

const rgb = (hex: number): Rgb => [(hex >> 16) & 255, (hex >> 8) & 255, hex & 255];
const css = ([r, g, b]: Rgb, a = 1) => (a >= 1 ? `rgb(${r} ${g} ${b})` : `rgb(${r} ${g} ${b} / ${a})`);
const mix = (a: Rgb, b: Rgb, t = 0.5): Rgb => [0, 1, 2].map((i) => Math.round(a[i] * (1 - t) + b[i] * t)) as Rgb;
const luminance = ([r, g, b]: Rgb) => (0.299 * r + 0.587 * g + 0.114 * b) / 255;

function legacyColors(variant: Variant, dark: boolean) {
  const background = rgb(variant.background);
  const accent = rgb(variant.accent);
  const text = rgb(variant.text);
  const danger = rgb(variant.danger);
  // Background lifted (night) or lowered (day) by 0.15 per channel.
  const shift = dark ? 38 : -38;
  const buttons = background.map((c) => Math.min(255, Math.max(0, c + shift))) as Rgb;
  const containers = dark ? 0.12 : 0.24;
  const borders = dark ? 0.3 : 0.6;
  const vars: Record<string, string> = {
    "--background": css(background),
    "--text": css(text),
    "--muted": css(text, dark ? 0.55 : 0.6),
    "--accent": css(accent),
    "--primary-fill": css(accent),
    "--on-accent": luminance(accent) > 0.5 ? "#000" : "#fff",
    "--accent-soft": css(accent, 0.22),
    "--accent-border": css(accent, 0.6),
    "--buttons": css(buttons),
    "--card": css(buttons, containers),
    "--border": css(buttons, borders),
    "--hover": css(mix(background, buttons)),
    "--header-start": css(buttons),
    "--header-end": css(mix(mix(accent, background), background)),
    "--footer": css(buttons, dark ? 0.6 : 0.5),
    "--danger": css(danger),
    "--warning": css(rgb(variant.starred)),
    "--alert": css(mix(background, danger, 0.18)),
    "--selection": css(accent, dark ? 0.35 : 0.25),
    "--search-match": css(rgb(variant.starred), 0.35),
  };
  for (const [name, colors] of Object.entries(TOKENS)) {
    vars[`--tok-${name}`] = css(colors[dark ? 0 : 1]);
  }
  return vars;
}

export const ZONKS = "Zonks";
export const PALETTE_LABELS: Record<string, string> = {
  [ZONKS]: ZONKS,
  ...Object.fromEntries(Object.entries(LEGACY_PALETTES).map(([key, value]) => [key, value.label])),
};

export function rendererTheme(family: string, dark: boolean): string {
  const name = Object.hasOwn(LEGACY_PALETTES, family) ? LEGACY_PALETTES[family].theme : "zonks";
  return dark ? name + "-dark" : name;
}

/** Explicit light and dark surfaces from the Zonks website. Keep the primary
 * button fill separate from the ink/jade used for small icons and focus. */
const ZONKS_COLORS = {
  "--background": ["#f5f0e5", "#101c25"],
  "--text": ["#101c25", "#f6efdd"],
  "--muted": ["#4b5957", "#bdc9bf"],
  "--accent": ["#295847", "#a7d1aa"],
  "--on-accent": ["#101c25", "#f6efdd"],
  "--primary-fill": ["#a7d1aa", "#295847"],
  "--accent-soft": ["#d6e5d1", "#244039"],
  "--accent-border": ["#295847", "#a7d1aa"],
  "--buttons": ["#718071", "#70867d"],
  "--card": ["#e8ebdd", "#152630"],
  "--border": ["#b3bba9", "#47605a"],
  "--hover": ["#dbe3d4", "#20343b"],
  "--header-start": ["#e8ebdd", "#152630"],
  "--header-end": ["#f5f0e5", "#101c25"],
  "--footer": ["#e8ebdd", "#152630"],
  "--danger": ["#8c372c", "#ffa596"],
  "--warning": ["#edc685", "#edc685"],
  "--alert": ["#f5dfd4", "#3d2d2c"],
  "--selection": ["#c7ddc6", "#294438"],
  "--search-match": ["#e8d6ab", "#51402f"],
  "--tok-keyword": ["#315242", "#edc685"],
  "--tok-name": ["#284f59", "#acd3ce"],
  "--tok-string": ["#355d39", "#b6d8a7"],
  "--tok-comment": ["#445449", "#b3beb4"],
  "--tok-operator": ["#76432e", "#efb794"],
  "--tok-number": ["#71425b", "#e7b6c7"],
  "--tok-type": ["#694a22", "#e2c68d"],
  "--tok-punctuation": ["#3e5052", "#b3c5c3"],
  "--tok-meta": ["#534975", "#cec1e1"],
};

/** Applies the palette to app chrome, CodeMirror and Web Awesome. */
export function applyTheme(family: string, dark: boolean) {
  const root = document.documentElement;
  const legacy = Object.hasOwn(LEGACY_PALETTES, family) ? LEGACY_PALETTES[family] : undefined;
  const vars = legacy
    ? legacyColors(legacy[dark ? "night" : "day"], dark)
    : Object.fromEntries(Object.entries(ZONKS_COLORS).map(([key, pair]) => [key, pair[dark ? 1 : 0]]));
  root.dataset.palette = legacy ? family : ZONKS;
  root.classList.toggle("wa-dark", !legacy && dark);
  for (const [name, value] of Object.entries(vars)) root.style.setProperty(name, value);
  root.dataset.dark = String(dark);
  root.style.colorScheme = dark ? "dark" : "light";
}
