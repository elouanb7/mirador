// Réglages: the real core's words and settings. The page answers for what depends on this computer
// (the AI tools installed) or on the keychain (the keys saved), and for an update of Mirador.

/** Runs in the page: it must not name anything outside itself. */
function onThisPage({ tab, saved = [], tools = null, update = null, models = null }) {
  localStorage.setItem("settings.tab", tab);
  localStorage.removeItem("mirador.update.postponed");
  const ask = async (command) => {
    const response = await fetch(`/bench/invoke/${command}`, {
      method: "POST",
      headers: { "x-mirador-bench": "1", "content-type": "application/json" },
      body: "{}",
    });
    return response.json();
  };
  const answers = {
    // The core's list, some of its keys saved.
    api_keys: async () =>
      (await ask("api_keys")).map((key) =>
        saved.includes(key.kind)
          ? { ...key, saved: true, isAbsent: false, status: "Enregistrée dans le trousseau." }
          : key,
      ),
  };
  if (tools) {
    answers.tool_versions = tools;
    // The folders as they read on any computer, and these tools found.
    answers.ai_tools = async () =>
      (await ask("ai_tools")).map((tool) => {
        const installed = tools.some((one) => one.id === tool.id);
        return {
          ...tool,
          installed: installed && !tool.upcoming,
          state: tool.upcoming ? tool.state : installed ? "Installé" : "Non installé",
        };
      });
  }
  if (update) {
    const idle = { current: "0.3.2", checking: false, downloading: null, ready: null, notesUrl: null };
    answers.update_status = { ...idle, installing: false, upToDate: false, error: null, ...update };
  }
  if (models) answers.openrouter_models = models;
  return answers;
}

const answers = (options) => `(${onThisPage})(${JSON.stringify(options)})`;

const version = (id, state, label, more = {}) => ({
  id,
  state,
  label,
  note: null,
  error: null,
  canUpdate: state === "available" || state === "failed",
  updatable: true,
  ...more,
});
const TOOLS = [
  version("claude-code", "available", "Version 2.1.336, la 2.1.355 est disponible"),
  version("codex", "updating", "Version 0.98.0, mise à jour vers la 0.99.1…"),
  version("gemini-cli", "upToDate", "Version 0.31.0, à jour"),
  version("opencode", "failed", "Version 1.4.2, la 1.5.0 est disponible", {
    error: "La mise à jour a échoué : le registre npm ne répond pas.",
  }),
];

const model = (id, name, maker, priceLabel) => ({ model: { id, name, context: 256_000 }, maker, priceLabel });
const MODELS = [
  model("openai/gpt-5.5", "GPT-5.5", "OpenAI", "2 $ / 10 $"),
  model("openai/gpt-5.5-mini", "GPT-5.5 mini", "OpenAI", "0,30 $ / 1,20 $"),
  model("mistralai/mistral-large-4", "Mistral Large 4", "Mistral", "1,50 $ / 6 $"),
  model("mistralai/devstral-3", "Devstral 3", "Mistral", "0,40 $ / 2 $"),
  model("x-ai/grok-5", "Grok 5", "xAI", "3 $ / 15 $"),
  model("x-ai/grok-code-2", "Grok Code 2", "xAI", ""),
];
const PICKED = MODELS.slice(2, 3).map((choice) => choice.model);

const query = (css) => `document.querySelector(${JSON.stringify(css)})`;
const BODY = ".mi-settings-body";
const reads = (view, text, css = BODY) =>
  view.until(`${query(css)}?.innerText.includes(${JSON.stringify(text)})`, `« ${text} »`);

/** Nothing sticks out of the window, no row out of its group. */
const fits = async (view) => {
  const out = await view.evaluate(`(() => {
    const end = window.innerWidth + 1;
    if (document.documentElement.scrollWidth > end) return "the page scrolls sideways";
    const body = ${query(BODY)};
    if (body.scrollWidth > body.clientWidth + 1) return "the settings scroll sideways";
    const wide = [...body.querySelectorAll("*")].filter((e) => e.getBoundingClientRect().right > end);
    return wide.map((e) => e.className || e.tagName).slice(0, 5).join(", ");
  })()`);
  if (out) throw new Error(`out of the window: ${out}`);
};
const open = async (view, text) => {
  await view.click("Réglages");
  await view.until(query(".mi-settings"), "the settings");
  await reads(view, text);
  await fits(view);
};
const scrollTo = (view, text) =>
  view.evaluate(`[...${query(BODY)}.querySelectorAll(".mi-group-title, .mi-section-title")]
    .find((e) => e.innerText.includes(${JSON.stringify(text)})).scrollIntoView({ block: "center" })`);

/** The settings changed for a scene, then as they were. */
let before = null;
const withSettings = (edit, play) => async (view, bench) => {
  const { settings } = await bench.invoke("get_state");
  before ??= settings;
  await bench.invoke("update_settings", { settings: { ...settings, ...edit } });
  await play(view, bench);
};
const clean = async ({ invoke }) => {
  if (before) await invoke("update_settings", { settings: before });
  before = null;
};

const scene = (name, tab, text, options = {}, more = {}) => ({
  name: `settings-${name}`,
  answers: answers({ tab, ...options }),
  play: (view) => open(view, text),
  ...more,
});
const SAVED = ["anthropic", "deepseek", "openrouter", "typesafe"];

export const SCENES = [
  scene("general", "general", "Apparence"),
  scene("update", "general", "Apparence", {
    tools: TOOLS,
    update: { ready: "0.3.3", notesUrl: "https://github.com/elouanb7/mirador/releases/tag/v0.3.3" },
  }),
  scene("tools", "tools", "Mises à jour", { tools: TOOLS }, { height: 1500 }),
  scene("tools-none", "tools", "Aucun outil d’IA", { tools: [] }),
  scene("keys", "keys", "Autres services", {}, { height: 1100 }),
  scene(
    "keys-saved",
    "keys",
    "Compte par défaut",
    { saved: SAVED, models: MODELS },
    {
      height: 1200,
      play: withSettings({ openrouterModels: PICKED, sessionAccount: "deepseek" }, async (view) => {
        await open(view, "facturées au token par DeepSeek");
      }),
      clean,
    },
  ),
  scene(
    "keys-models",
    "keys",
    "Compte par défaut",
    { saved: SAVED, models: MODELS },
    {
      height: 1100,
      play: withSettings({ openrouterModels: PICKED }, async (view) => {
        await open(view, "Mistral Large 4");
        await scrollTo(view, "Modèles d’OpenRouter");
        await view.click("Ajouter un modèle");
        await view.until(`document.querySelectorAll(".mi-choices-bubble .mi-choice").length === 5`, "the models");
      }),
      clean,
    },
  ),
  scene(
    "keys-account",
    "keys",
    "Compte par défaut",
    { saved: SAVED },
    {
      play: withSettings({ openrouterModels: PICKED }, async (view) => {
        await open(view, "Compte par défaut");
        await view.click("css=.mi-choice-pill");
        await view.until(`document.querySelectorAll(".mi-choices-bubble .mi-choice").length === 4`, "the accounts");
      }),
      clean,
    },
  ),
  scene("picker", "picker", "Choix du projet"),
  scene("dictation", "dictation", "Dictée"),
  scene("float", "float", "Fenêtre flottante"),
  scene("editors", "editors", "Éditeur"),
  scene("workspaces", "workspaces", "Dossiers ponctuels", {}, { height: 1100 }),
  scene("rules", "rules", "Toujours autorisé"),
  scene(
    "hint",
    "keys",
    "Modèles d’IA",
    {},
    {
      play: async (view) => {
        await open(view, "Modèles d’IA");
        await view.click("css=.mi-settings-body .mi-hint-btn");
        await view.until(query(".mi-hint-bubble"), "the hint");
      },
    },
  ),
  scene(
    "search",
    "general",
    "Apparence",
    { tools: TOOLS },
    {
      play: async (view) => {
        await open(view, "Apparence");
        await view.click("css=.mi-settings-nav input");
        await view.type("codex");
        await reads(view, "Codex");
      },
    },
  ),
  ...["general", "tools", "keys", "picker"].map((tab) =>
    scene(`narrow-${tab}`, tab, "", { saved: SAVED, tools: TOOLS }, { width: 760, height: 900, schemes: ["light"] }),
  ),
];
