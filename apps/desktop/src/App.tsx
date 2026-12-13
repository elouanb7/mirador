// One page for both windows: the main window, or the floating one (by the window's label).
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useAppState, useTheme } from "./state";
import { FloatWindow } from "./FloatWindow";
import { MainWindow } from "./MainWindow";
import { setLanguage } from "./i18n";

const isFloat = getCurrentWindow().label === "float";
document.documentElement.classList.toggle("is-float-window", isFloat);
// The system's theme until the core's settings arrive: no light flash in a dark window. The
// floating window is dark by default.
document.documentElement.dataset.theme =
  isFloat || window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";

export function App() {
  const state = useAppState();
  const scheme = useTheme(state, isFloat);
  if (!state) return null;
  // Before the texts are drawn: every component computes them at render, so a new language shows
  // at once, without reloading the window.
  setLanguage(state.language);
  return isFloat ? <FloatWindow state={state} scheme={scheme} /> : <MainWindow state={state} />;
}
