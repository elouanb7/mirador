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
    play: async (view) => {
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
  { name: "launch-narrow", width: 760, height: 620, play: (view) => write(view, REQUEST) },
  { name: "launch-wide", width: 2200, height: 1200, play: (view) => write(view, REQUEST) },
];
