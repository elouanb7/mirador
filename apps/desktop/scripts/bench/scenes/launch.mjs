// The field of a new conversation: its project, « Lancer » and its menu, an isolated copy, a
// permission mode, a copy being prepared; and a session running in Mirador.
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const open = async (view) => {
  await view.press("k", { ctrl: true });
  await view.until("document.querySelector('.mi-chat-field')", "the field");
};
/** Types the request and picks its project by hand. */
const write = async (view, text, project = "portail") => {
  await open(view);
  await view.type(text);
  await view.click("css=.mi-project-chip");
  await view.until("document.querySelector('.mi-project-list')", "the projects");
  await view.type(project);
  await view.press("Enter");
  await view.until("document.querySelector('.mi-project-chip.is-chosen')", "the project");
};
const menu = async (view) => {
  await view.until("!document.querySelector('.mi-launch-more').disabled", "the button");
  // The field settles (project, copy, modes) before the menu opens.
  await view.sleep(300);
  await view.click("css=.mi-launch-more");
  await view.until("document.querySelector('.mi-launch-menu')", "the menu");
};
const inCopy = async (view) => {
  await menu(view);
  await view.click("css=.mi-launch-menu .mi-menu-item:nth-of-type(3)");
};
const REQUEST = "Ajoute une recherche par ville dans la liste des clients";

/** A project whose copies run `command` first; its file goes with the scene. */
const prepares = (play, command) => async (view, bench) => {
  const folder = join(bench.world.folders.notebook, ".mirador");
  mkdirSync(folder, { recursive: true });
  writeFileSync(join(folder, "config.toml"), `[copies]\nsetup = ["${command}"]\n`);
  try {
    await play(view, bench);
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
};
const launchInCopy = async (view) => {
  await write(view, REQUEST, "carnet");
  await inCopy(view);
  await view.until("document.querySelector('.mi-task-lines')", "the copy's line");
  await view.until("document.querySelector('.mi-launch.is-live')", "ready to go");
};

/**
 * Runs in the page: two keys saved (this computer's keychain is not read), `account` paying by
 * default, or for the session just launched.
 */
function withKeys({ byDefault = null, label = null }) {
  const ask = async (command, args) => {
    const response = await fetch(`/bench/invoke/${command}`, {
      method: "POST",
      headers: { "x-mirador-bench": "1", "content-type": "application/json" },
      body: JSON.stringify(args),
    });
    const value = await response.json();
    if (!response.ok) throw value;
    return value;
  };
  return {
    chat_composer_info: async (args) => {
      const info = await ask("chat_composer_info", args);
      const of = (account, name) => (model) => ({
        detail: "",
        ...model,
        account,
        section: account === "subscription" ? name : `API · ${name}, facturé au token`,
        billed: account !== "subscription",
      });
      const launchModels = [
        ...info.models.map(of("subscription", "Abonnement Claude")),
        ...info.models.map(of("anthropic", "Anthropic")),
        ...[
          { alias: "deepseek-v4-pro", label: "DeepSeek V4 Pro" },
          { alias: "deepseek-flash", label: "DeepSeek Flash" },
        ].map(of("deepseek", "DeepSeek")),
      ];
      const launchDefault = launchModels.find((model) => model.account === byDefault) ?? null;
      return { ...info, launchModels, launchDefault };
    },
    // The real launch, on the subscription: the bench's Claude Code knows no other account.
    launch_hosted_in_copy: ({ choice, ...args }) =>
      ask("launch_hosted_in_copy", { ...args, choice: { ...choice, account: null } }),
    hosted_session: async (args) => {
      const view = await ask("hosted_session", args);
      return view && { ...view, accountLabel: label };
    },
  };
}
const keys = (options) => `(${withKeys})(${JSON.stringify(options)})`;
/** Runs in the page: what is picked while Claude works is heard, and takes a moment. */
function hearsChanges() {
  const soon = () => new Promise((done) => setTimeout(() => done(null), 1500));
  return { change_hosted_mode: soon, change_hosted_choice: soon };
}
/** Runs in the page: a pasted file is the one `play` wrote; the messages sent are noted. */
function joinsFile() {
  return {
    save_attachment: () => window.benchFile,
    send_to_hosted: async (args) => {
      const response = await fetch("/bench/invoke/send_to_hosted", {
        method: "POST",
        headers: { "x-mirador-bench": "1", "content-type": "application/json" },
        body: JSON.stringify(args),
      });
      if (!response.ok) throw await response.json();
      return null;
    },
  };
}
const called = async (view, command) =>
  (await view.evaluate(`window.benchCalls.filter(([name]) => name === ${JSON.stringify(command)})`)).map(
    ([, args]) => args,
  );
const MODEL = ".mi-chat-toolbar > .mi-chat-menu-btn:nth-last-child(3)";
const EFFORT = ".mi-chat-toolbar > .mi-chat-menu-btn:nth-last-child(2)";
const modelIs = (view, label) =>
  view.until(`document.querySelector(${JSON.stringify(MODEL)})?.innerText.trim() === ${JSON.stringify(label)}`, label);
const openModels = async (view) => {
  await view.sleep(300);
  await view.click(`css=${MODEL}`);
  await view.until("document.querySelector('.mi-chat-popup.is-model')", "the models");
};

export const SCENES = [
  { name: "launch-ready", play: (view) => write(view, REQUEST) },
  {
    name: "launch-projects",
    play: async (view) => {
      await open(view);
      await view.type("Ajoute une recherche par ville au portail");
      await view.until("document.querySelector('.mi-project-chip.is-chosen')", "the project found");
      await view.click("css=.mi-project-chip");
      await view.until("document.querySelector('.mi-project-list')", "the projects");
    },
  },
  {
    name: "launch-menu",
    play: async (view) => {
      await write(view, REQUEST);
      await menu(view);
    },
  },
  {
    name: "launch-copy",
    play: async (view) => {
      // Another session works in « portail »: the copy is there without asking.
      await write(view, REQUEST);
      await view.until("document.querySelector('.mi-task-lines')", "the copy's line");
      await menu(view);
      await view.click("css=.mi-launch-menu .mi-menu-item:last-of-type");
      await view.until("document.querySelector('.mi-task-line.is-top')", "the mode's line");
    },
  },
  {
    name: "launch-files",
    answers: `(${joinsFile})()`,
    play: async (view, bench) => {
      const path = join(bench.world.root, "Exemple Logo.pdf");
      writeFileSync(path, "%PDF-1.4\n");
      await view.evaluate(`window.benchFile = ${JSON.stringify({ kind: "file", path, name: "Exemple Logo.pdf" })}, 0`);
      await open(view);
      await view.type("@");
      await view.until("document.querySelector('.mi-chat-popup.is-projects')", "the projects");
      await view.sleep(150);
      await view.press("Enter");
      await view.until("document.querySelector('.mi-chat-popup.is-files .mi-chat-popup-name')", "the files");
    },
  },
  {
    name: "launch-effort",
    play: async (view) => {
      await write(view, REQUEST);
      await view.until("document.querySelectorAll('.mi-chat-toolbar > .mi-chat-menu-btn').length === 2", "the effort");
      await view.sleep(300);
      await view.click("css=.mi-chat-toolbar > .mi-chat-menu-btn:nth-last-child(2)");
      await view.until("document.querySelector('.mi-chat-popup.is-effort')", "the efforts");
      await view.press("ArrowDown");
    },
  },
  {
    name: "launch-commands",
    play: prepares(async (view) => {
      await launchInCopy(view);
      await view.press("Enter");
      await view.until("document.querySelector('.mi-dialog')", "the question");
    }, "sleep 30"),
  },
  {
    name: "launch-preparing",
    play: prepares(async (view) => {
      await launchInCopy(view);
      await view.press("Enter");
      // Asked once per command: the second theme finds it agreed.
      await view.until("document.querySelector('.mi-dialog, .mi-copy-launch')", "the question");
      if (await view.evaluate("Boolean(document.querySelector('.mi-dialog'))"))
        await view.click("Lancer les commandes");
      await view.until("document.querySelector('.mi-copy-launch')", "the preparation");
      await view.sleep(1200);
    }, "echo Installation des paquets && sleep 20"),
  },
  {
    name: "launch-failed",
    play: prepares(async (view) => {
      await launchInCopy(view);
      await view.press("Enter");
      await view.until("document.querySelector('.mi-dialog, .mi-copy-launch')", "the question");
      if (await view.evaluate("Boolean(document.querySelector('.mi-dialog'))"))
        await view.click("Lancer les commandes");
      await view.until("document.querySelector('.mi-copy-launch-failure')", "the failure");
    }, "echo Paquet introuvable && exit 1"),
  },
  {
    name: "launch-hosted",
    play: async (view) => {
      await write(view, REQUEST);
      await view.press("Enter");
      await view.until("document.querySelector('.mi-hosted-controls')", "the session");
      await view.until(
        "document.querySelector('.mi-hosted-controls .mi-chip-btn:not(:disabled)')",
        "the end of the turn",
      );
      await view.click("css=.mi-hosted-controls .mi-chip-btn");
    },
  },
  {
    // The mode, the model and the effort change while Claude works; « Accès complet » waits.
    name: "launch-live",
    answers: `(${hearsChanges})()`,
    play: async (view) => {
      await write(view, `${REQUEST}. Prends ton temps.`);
      await view.press("Enter");
      const mode = ".mi-hosted-controls .mi-chip-btn:not(:disabled)";
      await view.until(`document.querySelector(${JSON.stringify(mode)})`, "the mode, while Claude works");
      await view.sleep(600);
      await view.click(`css=${mode}`);
      await view.until("document.body.innerText.includes('Une fois le tour de Claude fini')", "full access waits");
      await view.click("Modifications acceptées");
      await view.until("document.querySelector('.mi-hosted-controls .mi-chip-btn:disabled')", "the change");
      await view.until(`document.querySelector(${JSON.stringify(mode)})`, "the change made");
      await openModels(view);
      await view.click("Sonnet 5.6");
      await modelIs(view, "Sonnet 5.6");
      await view.click(`css=${EFFORT}`);
      await view.until("document.querySelector('.mi-chat-popup.is-effort')", "the efforts");
      await view.click("Max");
      await view.sleep(300);
      const [{ mode: asked }] = await called(view, "change_hosted_mode");
      const [first] = await called(view, "change_hosted_choice");
      if (asked !== "acceptEdits" || first.choice.model !== "sonnet" || first.choice.effort !== null)
        throw new Error(`asked ${asked}, then ${JSON.stringify(first)}`);
      // One at a time: the effort goes once the model is in.
      await view.sleep(1500);
      const changes = await called(view, "change_hosted_choice");
      if (changes.length !== 2 || changes[1].choice.effort !== "max")
        throw new Error(`changed ${JSON.stringify(changes)}`);
      await view.click(`css=${EFFORT}`);
      await view.until("document.querySelector('.mi-chat-popup.is-effort')", "the efforts, still there");
    },
  },
  {
    // A message to a session that runs here, with a PDF and a file of the project: both are named
    // above its words, no path nor tag in them; a pasted text goes along, told apart.
    name: "launch-files",
    answers: `(${joinsFile})()`,
    play: async (view, bench) => {
      const path = join(bench.world.root, "Exemple Logo.pdf");
      writeFileSync(path, "%PDF-1.4\n");
      await view.evaluate(`window.benchFile = ${JSON.stringify({ kind: "file", path, name: "Exemple Logo.pdf" })}, 0`);
      await write(view, REQUEST);
      await view.press("Enter");
      await view.until("document.querySelector('.mi-hosted-controls')", "the session");
      await view.until("document.body.innerText.includes('C’est fait.')", "its first answer");
      await view.evaluate(`(() => {
        const paste = (fill) => {
          const clipboardData = new DataTransfer();
          fill(clipboardData);
          const field = document.querySelector(".mi-chat-field");
          field.dispatchEvent(new ClipboardEvent("paste", { clipboardData, bubbles: true, cancelable: true }));
        };
        paste((data) => data.items.add(new File(["%PDF-1.4"], "Exemple Logo.pdf", { type: "application/pdf" })));
        paste((data) => data.setData("text/plain", "erreur 1\\nerreur 2"));
      })()`);
      await view.until("document.querySelector('.mi-chat-chip')", "the PDF");
      await view.click("css=.mi-chat-field");
      await view.type("Regarde le logo @READ");
      await view.until("document.querySelector('.mi-chat-popup')", "the files of the project");
      await view.sleep(400);
      await view.press("Enter");
      await view.until("document.querySelectorAll('.mi-chat-chip').length === 2", "both files");
      await view.press("Enter");
      const last = "[...document.querySelectorAll('.mi-chat-user')].at(-1)";
      await view.until(`${last}?.querySelectorAll('.mi-chat-image-chip').length === 2`, "both files in the message");
      const shown = await view.evaluate(`${last}.querySelector('.mi-chat-bubble').innerText`);
      const words = shown.split("\n").filter((line) => line.trim() !== "");
      if (words.join("|") !== "README.md|Exemple-Logo.pdf|Regarde le logo")
        throw new Error(`shown: ${words.join("|")}`);
      const [{ pasted }] = await called(view, "send_to_hosted");
      if (pasted.length !== 1) throw new Error(`pasted: ${JSON.stringify(pasted)}`);
    },
  },
  {
    // One account: the models without titles.
    name: "launch-models-one",
    play: async (view) => {
      await write(view, REQUEST);
      await modelIs(view, "Modèle");
      await openModels(view);
    },
  },
  {
    // « Compte par défaut » is a key: it is said before anything is picked.
    name: "launch-models",
    answers: keys({ byDefault: "deepseek" }),
    play: async (view) => {
      await write(view, REQUEST);
      await modelIs(view, "DeepSeek V4 Pro · API");
      await openModels(view);
      await view.until("document.querySelectorAll('.mi-chat-popup .mi-menu-heading').length === 3", "the accounts");
      const [chosen] = await view.evaluate(
        "[...document.querySelectorAll('.mi-chat-popup [aria-selected=true]')].map((row) => row.innerText.trim())",
      );
      if (!chosen?.startsWith("DeepSeek V4 Pro")) throw new Error(`the list opens on ${chosen}`);
    },
  },
  {
    // « portail » has a session at work: this one goes in a copy. The same model twice: the one picked is paid with the key, and the launch says so.
    name: "launch-api",
    answers: keys({ label: "API · Anthropic" }),
    play: async (view) => {
      await write(view, REQUEST);
      await modelIs(view, "Modèle");
      await openModels(view);
      const last =
        "[...document.querySelectorAll('.mi-chat-popup-row')].filter((row) => row.innerText.startsWith('Opus')).at(-1)";
      await view.evaluate(`${last}.scrollIntoView({ block: "nearest" }); ${last}.setAttribute("data-bench", "here")`);
      const label = await view.evaluate(`${last}.querySelector(".mi-chat-popup-label").innerText`);
      await view.click("css=[data-bench]");
      await modelIs(view, `${label} · API`);
      await view.press("Enter");
      await view.until("document.querySelector('.mi-hosted-controls')", "the session");
      const { model, account } = await view.evaluate(
        "window.benchCalls.filter(([name]) => name === 'launch_hosted_in_copy').at(-1)[1].choice",
      );
      if (account !== "anthropic" || !model) throw new Error(`launched with ${model} on ${account}`);
      await view.until(
        "document.querySelector('.mi-hosted-status')?.innerText.startsWith('API · Anthropic · ')",
        "who pays",
      );
    },
  },
  { name: "launch-narrow", width: 760, height: 620, play: (view) => write(view, REQUEST) },
  { name: "launch-wide", width: 2200, height: 1200, play: (view) => write(view, REQUEST) },
];
