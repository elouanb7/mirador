// « Copies isolées » on a workspace's page: real copies of « studio », made, prepared, integrated and
// removed by the core. Each scene makes its own; none is left after its picture.
import { execFileSync, spawn } from "node:child_process";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { says, transcript, user } from "../world.mjs";

const SESSION = "11111111-0000-4000-8000-000000000021";
/** The copy it works in. */
let sessionFolder = null;
const ROWS = "document.querySelectorAll('.mi-copy')";

const shows = (view, text) => view.until(`document.body.innerText.includes(${JSON.stringify(text)})`, `« ${text} »`);
const same = (got, wanted, what) => {
  if (JSON.stringify(got) !== JSON.stringify(wanted)) throw new Error(`${what}: ${JSON.stringify(got)}`);
};

/** What a scene does to the copies of « studio ». */
const workshop = async ({ invoke, world }) => {
  const repository = world.folders.studio;
  const { workspaces } = await invoke("get_state");
  const { id: workspaceId } = workspaces.find((workspace) => workspace.name === "studio");
  const git = (folder, ...args) =>
    execFileSync("git", args, { cwd: folder, env: { ...process.env, ...world.env }, stdio: "pipe" });
  const write = (folder, name, text) => {
    mkdirSync(dirname(join(folder, name)), { recursive: true });
    writeFileSync(join(folder, name), text);
  };
  const list = () => invoke("workspace_copies", { workspaceId });
  const copyOf = async (folder) => (await list()).find((copy) => copy.folder === folder);
  const tell = (cwd, name, more = {}) =>
    new Promise((resolve) => {
      const path = join(world.env.CLAUDE_CONFIG_DIR, "projects", cwd.replace(/[^A-Za-z0-9]/g, "-"), `${SESSION}.jsonl`);
      const child = spawn(world.hook, [], { env: world.env, stdio: ["pipe", "ignore", "inherit"] });
      child.on("exit", resolve);
      child.stdin.end(
        JSON.stringify({ hook_event_name: name, session_id: SESSION, cwd, transcript_path: path, ...more }),
      );
    });
  return {
    workspaceId,
    list,
    git,
    write,
    repository,
    /** `.mirador/config.toml`, its commands agreed unless `asks`. */
    async project(settings, { asks = false } = {}) {
      write(repository, ".mirador/config.toml", `[copies]\n${settings}\n`);
      const commands = asks ? null : await invoke("copy_commands_to_confirm", { repository, folder: null });
      if (commands) await invoke("confirm_copy_commands", { commands });
    },
    /** As « Lancer » in a copy, without the session; `until` its preparation is there. */
    async make(text, until = "ready") {
      const { folder } = await invoke("make_copy_for_task", {
        workspaceId,
        copy: { repository, base: null },
        task: { text, mentions: [], attachments: [], issueId: null },
        suggestedId: null,
        place: { kind: "mirador" },
      });
      for (let i = 0; i < 100; i++) {
        const copy = await copyOf(folder);
        if (copy?.preparation.state === until) return folder;
        await new Promise((resolve) => setTimeout(resolve, 100));
      }
      throw new Error(`never ${until}: ${JSON.stringify((await copyOf(folder))?.preparation)}`);
    },
    commit(folder, name, text) {
      write(folder, name, text);
      git(folder, "add", name);
      git(folder, "commit", "-qm", `Ajoute ${name}`);
    },
    /** A session that works in the copy. */
    async work(folder, prompt) {
      const lines = transcript(SESSION, folder, Date.now() - 6 * 60_000, [user(prompt), says("Je regarde.")]);
      write(
        join(world.env.CLAUDE_CONFIG_DIR, "projects", folder.replace(/[^A-Za-z0-9]/g, "-")),
        `${SESSION}.jsonl`,
        lines.map((line) => JSON.stringify(line)).join("\n") + "\n",
      );
      sessionFolder = folder;
      await tell(folder, "SessionStart", { source: "startup" });
      await tell(folder, "UserPromptSubmit", { prompt });
    },
    async clean() {
      if (sessionFolder) await tell(sessionFolder, "SessionEnd");
      sessionFolder = null;
      for (const { folder } of await list()) {
        const { loss } = (await copyOf(folder)) ?? {};
        await invoke("remove_copy", { folder, accepted: loss ?? null, skipTeardown: true });
      }
      const first = String(git(repository, "rev-list", "--max-parents=0", "HEAD")).trim();
      git(repository, "reset", "-q", "--hard", first);
      rmSync(join(repository, ".mirador"), { recursive: true, force: true });
    },
  };
};

const withCopies = (play) => async (view, bench) => play(view, await workshop(bench));
const toPage = async (view, count) => {
  await view.click("css=.mi-nav[title^='studio']");
  await view.until(`${ROWS}.length === ${count}`, `${count} copies`);
  await view.evaluate("document.querySelector('#copies').scrollIntoView({ block: 'center' })");
};
const row = (text) => `[...${ROWS}].find((row) => row.innerText.includes(${JSON.stringify(text)}))`;
const click = async (view, text, button) => {
  const own = `${row(text)}?.querySelectorAll("button") ?? []`;
  const found = `[...(${own})].find((one) => one.innerText.trim() === ${JSON.stringify(button)} && !one.disabled)`;
  await view.until(`Boolean(${found})`, `« ${button} » on « ${text} »`);
  await view.evaluate(`${found}.setAttribute("data-bench", "here")`);
  await view.click("css=[data-bench]");
  await view.evaluate(`document.querySelectorAll("[data-bench]").forEach((e) => e.removeAttribute("data-bench"))`);
};

/** Four: a session at work, commits to integrate, everything at once, nothing yet. */
const several = withCopies(async (view, studio) => {
  await studio.make("Préparer la page des tarifs");
  await studio.project("ports = 10");
  const print = await studio.make(
    "Exporter chaque planche en PDF, avec ses annotations, ses repères de coupe et la légende des couleurs du client",
  );
  studio.commit(print, "print.ts", "export const margin = 12;\n");
  studio.commit(print, "legend.ts", "export const legend = [];\n");
  studio.write(print, "draft.md", "À relire\n");
  const palette = await studio.make("Garder la dernière couleur choisie");
  studio.commit(palette, "palette.ts", "export const last = null;\n");
  const theme = await studio.make("Ajouter un thème sombre");
  studio.write(theme, "theme.css", ":root { color-scheme: dark; }\n");
  await studio.work(theme, "Ajouter un thème sombre");
  await toPage(view, 4);
  await view.until(`Boolean(${row("Ajouter un thème sombre")}?.querySelector(".mi-copy-session"))`, "its session");
  // The same buttons at the same place on each row, and nothing out of it.
  const places = await view.evaluate(`[...new Set([...${ROWS}].map((row) => {
    const box = row.getBoundingClientRect();
    const buttons = [...row.querySelectorAll(".mi-copy-buttons > .mi-btn")].map((one) => one.getBoundingClientRect());
    if (buttons.at(-1).right > box.right - 15 || row.scrollWidth > row.clientWidth) return "out of its row";
    return buttons.map(({ left, width }) => left + " " + width).join(", ");
  }))]`);
  same(places.length, 1, `the buttons are at ${places.join(" / ")}`);
  if (places[0] === "out of its row") throw new Error(places[0]);
});

const PLAYED = [
  { name: "copies", height: 900, play: several },
  { name: "copies-narrow", width: 760, height: 900, play: several },
  { name: "copies-wide", width: 2200, height: 1000, schemes: ["light"], play: several },
  {
    // What would be lost is asked, and nothing goes before the answer.
    name: "copies-remove",
    play: withCopies(async (view, studio) => {
      const copy = await studio.make("Exporter les planches en PDF");
      studio.commit(copy, "print.ts", "export const margin = 12;\n");
      studio.write(copy, "draft.md", "À relire\n");
      await studio.make("Ajouter un thème sombre");
      await toPage(view, 2);
      await click(view, "Exporter les planches", "Supprimer");
      await shows(view, "Supprimer définitivement");
      same((await studio.list()).length, 2, "copies before the answer");
      await click(view, "Exporter les planches", "Annuler");
      await view.until("!document.querySelector('.mi-copy-more.is-question')", "the question gone");
      same((await studio.list()).length, 2, "copies after « Annuler »");
      await click(view, "Exporter les planches", "Supprimer");
      await shows(view, "Supprimer définitivement");
    }),
  },
  {
    name: "copies-remove-narrow",
    width: 760,
    schemes: ["light"],
    play: withCopies(async (view, studio) => {
      const copy = await studio.make("Exporter les planches en PDF");
      studio.commit(copy, "print.ts", "export const margin = 12;\n");
      studio.write(copy, "draft.md", "À relire\n");
      await toPage(view, 1);
      await click(view, "Exporter les planches", "Supprimer");
      await shows(view, "Supprimer définitivement");
    }),
  },
  {
    name: "copies-removed",
    schemes: ["dark"],
    play: withCopies(async (view, studio) => {
      const copy = await studio.make("Exporter les planches en PDF");
      studio.write(copy, "draft.md", "À relire\n");
      await studio.make("Ajouter un thème sombre");
      await toPage(view, 2);
      await click(view, "Exporter les planches", "Supprimer");
      await click(view, "Exporter les planches", "Supprimer définitivement");
      await view.until(`${ROWS}.length === 1 && document.querySelector(".mi-copies-notice")`, "one less, and said");
      // Nothing to lose: at once.
      await click(view, "Ajouter un thème sombre", "Supprimer");
      await view.until(`${ROWS}.length === 0 && document.querySelector(".mi-copies-notice")`, "none left");
      same((await studio.list()).length, 0, "copies left");
    }),
  },
  {
    name: "copies-integrated",
    schemes: ["light"],
    play: withCopies(async (view, studio) => {
      const copy = await studio.make("Garder la dernière couleur choisie");
      studio.commit(copy, "palette.ts", "export const last = null;\n");
      await toPage(view, 1);
      await click(view, "Garder la dernière couleur", "Intégrer");
      await view.until("document.querySelector('.mi-copies-notice')", "the message");
      same(String(studio.git(studio.repository, "ls-files", "palette.ts")).trim(), "palette.ts", "in the project");
    }),
  },
  {
    // Refused by git: said on the copy's own row, the project as it was.
    name: "copies-refused",
    play: withCopies(async (view, studio) => {
      const copy = await studio.make("Garder la dernière couleur choisie");
      await studio.make("Ajouter un thème sombre");
      studio.commit(copy, "README.md", "# Le studio\n");
      studio.commit(studio.repository, "README.md", "# L’atelier\n");
      await toPage(view, 2);
      await click(view, "Garder la dernière couleur", "Intégrer");
      await view.until(`Boolean(${row("Garder la dernière couleur")}?.querySelector(".is-error"))`, "why");
      same(await view.evaluate(`Boolean(${row("Ajouter un thème")}.querySelector(".is-error"))`), false, "elsewhere");
    }),
  },
  {
    name: "copies-preparing",
    play: withCopies(async (view, studio) => {
      await studio.project(`setup = ["echo Installation de 412 paquets && sleep 15"]`);
      await studio.make("Exporter les planches en PDF", "running");
      await toPage(view, 1);
      await view.until("document.querySelector('.mi-copy-last')", "what the command says");
      await click(view, "Exporter les planches", "Journal");
      await view.until("window.benchCalls.some(([name]) => name === 'open_copy_log')", "the log opened");
    }),
  },
  {
    // A command changed since: asked again before it runs.
    name: "copies-prepare-again",
    play: withCopies(async (view, studio) => {
      await studio.project(`setup = ["echo Paquet introuvable && exit 1"]`);
      await studio.make("Exporter les planches en PDF", "failed");
      await studio.project(`setup = ["echo Installation ${Date.now()}"]`, { asks: true });
      await toPage(view, 1);
      await click(view, "Exporter les planches", "Préparer à nouveau");
      await view.until("document.querySelector('.mi-dialog')", "the question");
      same((await studio.list())[0].preparation.state, "failed", "the preparation before the answer");
      await view.click("css=.mi-dialog .mi-btn:not(.mi-btn--accent)");
      await view.until("!document.querySelector('.mi-dialog')", "the question gone");
      await view.until(`!${row("Exporter")}.querySelector(".mi-busy")`, "nothing under way");
      same((await studio.list())[0].preparation.state, "failed", "the preparation after « Annuler »");
    }),
  },
  {
    name: "copies-teardown",
    play: withCopies(async (view, studio) => {
      await studio.project(`teardown = ["echo Base de test introuvable && exit 1"]`);
      await studio.make("Exporter les planches en PDF");
      await toPage(view, 1);
      await click(view, "Exporter les planches", "Supprimer");
      await shows(view, "Supprimer sans le script de fin");
    }),
  },
];

export const SCENES = PLAYED.map((scene) => ({
  ...scene,
  clean: async (bench) => (await workshop(bench)).clean(),
}));
