/**
 * The colors of the page: light, dark or those of the device. `data-theme` on the root sets the page's `color-scheme`,
 * which the `light-dark()` colors follow; the editor also needs to know which of its base themes to use.
 */
import { defaultHighlightStyle, HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { Compartment, type Extension } from "@codemirror/state";
import { EditorView } from "@codemirror/view";

export type Theme = "auto" | "light" | "dark";

// Also read by the script in the head of index.html, which sets `data-theme` before the first paint.
const KEY = "yomi-playground-theme";
const deviceDark = matchMedia("(prefers-color-scheme: dark)");

export function theme(): Theme {
  const t = document.documentElement.dataset.theme;
  return t === "light" || t === "dark" ? t : "auto";
}

export function setTheme(t: Theme) {
  localStorage.setItem(KEY, t);
  document.documentElement.dataset.theme = t;
}

const isDark = () => (theme() === "auto" ? deviceDark.matches : theme() === "dark");

/** Calls `changed` when the device goes between light and dark while the page follows it. */
export function onDeviceTheme(changed: () => void) {
  deviceDark.addEventListener("change", () => {
    if (theme() === "auto") changed();
  });
}

/** The dark counterparts of the colors in CodeMirror's default highlight style. */
export const DARK_COLORS: Record<string, string> = {
  "#404740": "#a8b3a8",
  "#708": "#d49bf0",
  "#219": "#a9b4ff",
  "#164": "#8fd3a4",
  "#a11": "#f4a68c",
  "#e40": "#ffb35c",
  "#00f": "#8ab8ff",
  "#30a": "#bfa8ff",
  "#085": "#5fd0ac",
  "#167": "#6cc7de",
  "#256": "#7fc6d6",
  "#00c": "#8ab8ff",
  "#940": "#c79f72",
  "#f00": "#ff7b72",
};

const highlight = syntaxHighlighting(
  HighlightStyle.define(
    defaultHighlightStyle.specs.map((s) => (s.color in DARK_COLORS ? { ...s, color: `light-dark(${s.color}, ${DARK_COLORS[s.color]})` } : s)),
  ),
);

const base = new Compartment();
const baseTheme = () => EditorView.darkTheme.of(isDark());

/** The colors of the editor. */
export const editorTheme = (): Extension => [highlight, base.of(baseTheme())];

/** The effect that gives a state the base theme for the colors of the page as they are now. */
export const themeEffect = () => base.reconfigure(baseTheme());
