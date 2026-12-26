import {
  Hct,
  MaterialDynamicColors,
  SchemeContent,
  SchemeExpressive,
  SchemeTonalSpot,
  SchemeVibrant,
  argbFromHex,
  hexFromArgb,
  sourceColorFromImage,
} from "@material/material-color-utilities";

export type ThemeStyleVariant = "tonal_spot" | "vibrant" | "expressive" | "content";

export interface SeedPreset {
  name: string;
  hex: string; // "default" 表示纯净 Shadcn 中性黑白灰
}

export const SEED_PRESETS: SeedPreset[] = [
  { name: "Shadcn 原生", hex: "default" },
  { name: "HazeLab 紫", hex: "#6650A4" },
  { name: "Pixel 蓝", hex: "#1A73E8" },
  { name: "薄荷绿", hex: "#006D43" },
  { name: "暖琥珀", hex: "#B55400" },
  { name: "樱花粉", hex: "#984061" },
  { name: "深海青", hex: "#006874" },
];

export const STYLE_VARIANTS: Array<{
  value: ThemeStyleVariant;
  label: string;
}> = [
  { value: "tonal_spot", label: "标准莫奈" },
  { value: "vibrant", label: "鲜明活力" },
  { value: "expressive", label: "撞色表现" },
  { value: "content", label: "还原原色" },
];

const SEED_STORAGE_KEY = "airadb.shadcnSeedColor";
const STYLE_STORAGE_KEY = "airadb.themeStyle";
const DARK_STORAGE_KEY = "airadb.themeDark";

const CSS_TOKEN_KEYS = [
  "--background",
  "--foreground",
  "--card",
  "--card-foreground",
  "--popover",
  "--popover-foreground",
  "--primary",
  "--primary-foreground",
  "--secondary",
  "--secondary-foreground",
  "--muted",
  "--muted-foreground",
  "--accent",
  "--accent-foreground",
  "--destructive",
  "--destructive-foreground",
  "--border",
  "--input",
  "--ring",
] as const;

const mdc = new MaterialDynamicColors();

export function normalizeSeed(raw: string): string {
  const trimmed = raw.trim();
  if (trimmed === "default") return "default";
  const cleaned = trimmed.replace(/^#/, "");
  if (/^[0-9a-fA-F]{6}$/.test(cleaned)) {
    return `#${cleaned.toUpperCase()}`;
  }
  return "default";
}

export function loadSavedThemeSettings(): {
  seedHex: string;
  style: ThemeStyleVariant;
  isDark: boolean;
} {
  const rawSeed = localStorage.getItem(SEED_STORAGE_KEY);
  const seedHex = rawSeed ? normalizeSeed(rawSeed) : "default";
  const rawStyle = localStorage.getItem(STYLE_STORAGE_KEY);
  const style: ThemeStyleVariant =
    rawStyle === "vibrant" ||
    rawStyle === "expressive" ||
    rawStyle === "content" ||
    rawStyle === "tonal_spot"
      ? rawStyle
      : "tonal_spot";
  const isDark = localStorage.getItem(DARK_STORAGE_KEY) === "1";
  return { seedHex, style, isDark };
}

export function saveThemeSettings(
  seedHex: string,
  style: ThemeStyleVariant,
  isDark: boolean,
) {
  localStorage.setItem(SEED_STORAGE_KEY, normalizeSeed(seedHex));
  localStorage.setItem(STYLE_STORAGE_KEY, style);
  localStorage.setItem(DARK_STORAGE_KEY, isDark ? "1" : "0");
}

function createScheme(
  seedHex: string,
  isDark: boolean,
  style: ThemeStyleVariant,
) {
  const hct = Hct.fromInt(argbFromHex(seedHex));
  switch (style) {
    case "vibrant":
      return new SchemeVibrant(hct, isDark, 0.0);
    case "expressive":
      return new SchemeExpressive(hct, isDark, 0.0);
    case "content":
      return new SchemeContent(hct, isDark, 0.0);
    case "tonal_spot":
    default:
      return new SchemeTonalSpot(hct, isDark, 0.0);
  }
}

export function buildShadcnMonetTokens(
  seedHex: string,
  isDark: boolean,
  style: ThemeStyleVariant,
): Record<string, string> {
  const norm = normalizeSeed(seedHex);
  if (norm === "default") {
    return isDark
      ? {
          "--background": "#141414",
          "--foreground": "#fafafa",
          "--card": "#1c1c1c",
          "--card-foreground": "#fafafa",
          "--popover": "#1c1c1c",
          "--popover-foreground": "#fafafa",
          "--primary": "#ededed",
          "--primary-foreground": "#171717",
          "--secondary": "#262626",
          "--secondary-foreground": "#fafafa",
          "--muted": "#262626",
          "--muted-foreground": "#a1a1aa",
          "--accent": "#2e2e2e",
          "--accent-foreground": "#fafafa",
          "--destructive": "#ef4444",
          "--destructive-foreground": "#fafafa",
          "--border": "rgba(255,255,255,0.1)",
          "--input": "rgba(255,255,255,0.15)",
          "--ring": "#71717a",
        }
      : {
          "--background": "#ffffff",
          "--foreground": "#09090b",
          "--card": "#ffffff",
          "--card-foreground": "#09090b",
          "--popover": "#ffffff",
          "--popover-foreground": "#09090b",
          "--primary": "#18181b",
          "--primary-foreground": "#fafafa",
          "--secondary": "#f4f4f5",
          "--secondary-foreground": "#18181b",
          "--muted": "#f4f4f5",
          "--muted-foreground": "#71717a",
          "--accent": "#f4f4f5",
          "--accent-foreground": "#18181b",
          "--destructive": "#dc2626",
          "--destructive-foreground": "#fafafa",
          "--border": "#e4e4e7",
          "--input": "#e4e4e7",
          "--ring": "#a1a1aa",
        };
  }

  const s = createScheme(norm, isDark, style);
  const c = (dyn: ReturnType<MaterialDynamicColors["primary"]>) =>
    hexFromArgb(dyn.getArgb(s));

  return {
    "--background": c(mdc.surface()),
    "--foreground": c(mdc.onSurface()),
    "--card": c(mdc.surfaceContainerLowest()),
    "--card-foreground": c(mdc.onSurface()),
    "--popover": c(mdc.surfaceContainerLow()),
    "--popover-foreground": c(mdc.onSurface()),
    "--primary": c(mdc.primary()),
    "--primary-foreground": c(mdc.onPrimary()),
    "--secondary": c(mdc.secondaryContainer()),
    "--secondary-foreground": c(mdc.onSecondaryContainer()),
    "--muted": c(mdc.surfaceContainer()),
    "--muted-foreground": c(mdc.onSurfaceVariant()),
    "--accent": c(mdc.primaryContainer()),
    "--accent-foreground": c(mdc.onPrimaryContainer()),
    "--destructive": c(mdc.error()),
    "--destructive-foreground": c(mdc.onError()),
    "--border": c(mdc.outlineVariant()),
    "--input": c(mdc.outlineVariant()),
    "--ring": c(mdc.primary()),
  };
}

export function applyShadcnTheme(
  seedHex: string,
  style: ThemeStyleVariant,
  isDark: boolean,
) {
  const root = document.documentElement;
  root.classList.toggle("dark", isDark);

  const norm = normalizeSeed(seedHex);
  if (norm === "default") {
    for (const key of CSS_TOKEN_KEYS) {
      root.style.removeProperty(key);
    }
    return;
  }

  const tokens = buildShadcnMonetTokens(norm, isDark, style);
  for (const [k, v] of Object.entries(tokens)) {
    root.style.setProperty(k, v);
  }
}

export async function extractSeedFromImageBlob(blob: Blob): Promise<string> {
  const url = URL.createObjectURL(blob);
  try {
    const img = await new Promise<HTMLImageElement>((resolve, reject) => {
      const el = new Image();
      el.onload = () => resolve(el);
      el.onerror = () => reject(new Error("图片解码失败"));
      el.src = url;
    });
    const argb = await sourceColorFromImage(img);
    return hexFromArgb(argb).toUpperCase();
  } finally {
    URL.revokeObjectURL(url);
  }
}

export async function extractSeedFromBytes(bytes: number[]): Promise<string> {
  const blob = new Blob([new Uint8Array(bytes)]);
  return extractSeedFromImageBlob(blob);
}
