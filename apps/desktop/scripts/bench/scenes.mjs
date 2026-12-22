// The scenes of the bench: a name, what to click, and the size. `answers` (JavaScript) replaces
// what a command would answer, for what needs Linear or GitHub.

import { SCENES as copies } from "./scenes/copies.mjs";
import { SCENES as launch } from "./scenes/launch.mjs";
import { SCENES as linear } from "./scenes/linear.mjs";
import { SCENES as review } from "./scenes/review.mjs";
import { SCENES as settings } from "./scenes/settings.mjs";
import { SCENES as tasks } from "./scenes/tasks.mjs";
import { SCENES as wrapup } from "./scenes/wrapup.mjs";

export const SCENES = [
  { name: "overview" },
  {
    name: "chat",
    play: async (view) => {
      await view.press("k", { ctrl: true });
      await view.until("document.querySelector('textarea')", "the field");
    },
  },
  { name: "float", query: { window: "float" }, width: 544, height: 320 },
  ...launch,
  ...linear,
  ...review,
  ...wrapup,
  ...copies,
  ...settings,
  ...tasks,
];
