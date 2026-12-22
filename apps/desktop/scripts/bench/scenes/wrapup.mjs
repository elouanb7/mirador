// The scenes of « Suivi », the queue of tasks and the alerts (see ../scenes.mjs). The files, git, the
// queue and the alerts are the real ones of the bench's world, with what `prepare` adds; GitHub and
// Linear are answered here, and so is opening the editor.
import { execFileSync } from "node:child_process";
import { appendFileSync, mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { SESSIONS } from "../world.mjs";
import { linear } from "./linear.mjs";

const DAY = 24 * 3_600_000;

const TASKS = [
  "Exporter les tournées du jour en PDF, une page par véhicule, avec le logo de l’atelier.",
  "Prévenir le client par e-mail quand sa livraison a plus de quinze minutes de retard : reprends le modèle des confirmations, garde le lien de suivi, et n’envoie rien deux fois pour la même tournée.",
  "Mettre à jour les dépendances.",
];

let prepared = false;

/** What the three projects have left: work to push, a second « À valider », a test that fails. */
function prepare({ root, env, folders, talks }) {
  if (prepared) return;
  prepared = true;
  const git = (folder, args, more = {}) =>
    execFileSync("git", args, { cwd: folder, env: { ...env, ...more }, stdio: "pipe" });
  const { studio, notebook } = folders;
  for (const [folder, name] of [
    [studio, "studio"],
    [notebook, "carnet"],
  ]) {
    const remote = join(root, "remotes", `${name}.git`);
    mkdirSync(remote, { recursive: true });
    git(remote, ["init", "-q", "--bare"]);
    git(folder, ["remote", "add", "origin", remote]);
    git(folder, ["push", "-qu", "origin", "main"]);
  }
  for (const text of ["Couleurs du thème sombre", "Le réglage du thème"])
    git(studio, ["commit", "-qm", text, "--allow-empty"]);
  const copy = join(env.HOME, "Copies", "studio-icones");
  git(studio, ["worktree", "add", "-q", "-b", "icones-plus-nettes-sur-les-grands-ecrans", copy]);
  writeFileSync(join(copy, "icons.svg"), "<svg/>\n");
  writeFileSync(join(copy, "README.md"), "# studio\n\nLes icônes.\n");

  // Not touched for two weeks: folded.
  writeFileSync(
    join(notebook, "STATUS.md"),
    `# État du projet

## À valider
- Le rangement par client : ouvrir le dossier « Perrin », vérifier que les six notes de réunion y sont, que leurs dates sont celles des réunions et non celles des fichiers, puis chercher « devis » dans tout le carnet et retrouver les trois notes qui en parlent, celle de mars comprise ; enfin renommer un client et voir ses notes le suivre sans doublon ni dossier vide laissé derrière.
- L’import des anciennes notes.
`,
  );
  const old = new Date(Date.now() - 40 * DAY).toISOString();
  git(notebook, ["add", "-A"]);
  git(notebook, ["commit", "-qm", "Notes par client"], { GIT_AUTHOR_DATE: old, GIT_COMMITTER_DATE: old });

  // The same test fails three times in a row.
  const [cwd, transcript] = talks[SESSIONS.studio];
  const at = (minutes) => new Date(Date.now() - minutes * 60_000).toISOString();
  const line = (type, uuid, timestamp, message) =>
    JSON.stringify({ parentUuid: null, uuid, sessionId: SESSIONS.studio, cwd, type, timestamp, message });
  const lines = [6, 4, 2].flatMap((minutes, i) => [
    line("assistant", `wrapup-${i}-call`, at(minutes), {
      id: `msg_wrapup_${i}`,
      type: "message",
      role: "assistant",
      model: "claude-opus-5-5",
      content: [{ type: "tool_use", id: `w${i}`, name: "Bash", input: { command: "pnpm test" } }],
      stop_reason: "tool_use",
      usage: { input_tokens: 900, output_tokens: 200, cache_read_input_tokens: 61_000 },
    }),
    line("user", `wrapup-${i}-result`, at(minutes - 1), {
      role: "user",
      content: [
        { type: "tool_result", tool_use_id: `w${i}`, is_error: true, content: "Exit code 1\n2 failed, 29 passed" },
      ],
    }),
  ]);
  appendFileSync(transcript, `${lines.join("\n")}\n`);
}

/** The same start for each scene and each theme: nothing ticked, three tasks for the first project. */
async function fresh(view, { invoke, world }) {
  prepare(world);
  for (const group of await invoke("validations"))
    for (const item of group.items)
      if (item.isValidated) await invoke("set_validated", { folder: group.folder, text: item.text, validated: false });
  for (const task of await invoke("queued_tasks")) await invoke("remove_queued_task", { id: task.id });
  const { workspaces } = await invoke("get_state");
  const portal = workspaces.find((w) => w.name === "portail");
  for (const text of TASKS) await invoke("queue_task", { workspaceId: portal.id, text });
  // The page reads its lists again with this new state.
  await view.until("document.querySelectorAll('.mi-table--sessions .mi-note').length >= 2", "the alert and the task");
}

const SUIVI = "document.querySelector('.mi-wrapup-item') && document.querySelector('.mi-wrapup-work')";
const openPage = async (view, bench) => {
  await fresh(view, bench);
  await view.click("Suivi");
  await view.until(SUIVI, "« Suivi »");
};
/** `document.body` holds this text. */
const shows = (view, text) => view.until(`document.body.innerText.includes(${JSON.stringify(text)})`, `« ${text} »`);
const openProject = async (view, bench) => {
  await fresh(view, bench);
  await view.click("css=.mi-nav[title^='portail']");
  await view.until("document.querySelectorAll('.mi-tasks-row').length === 4", "the queue");
};
const queue = (view) => view.evaluate("[...document.querySelectorAll('.mi-tasks-text')].map((e) => e.innerText)");
const same = (got, wanted, what) => {
  if (JSON.stringify(got) !== JSON.stringify(wanted)) throw new Error(`${what}: ${JSON.stringify(got)}`);
};

const PULL = (number, title, more) => `{
  workspaceId: 1, project: "atelier/portail", number: ${number}, title: ${JSON.stringify(title)},
  url: "https://github.com/atelier/portail/pull/${number}", stateLabel: "En attente de relecture",
  isBlocked: false, at: Date.now() - 3 * 3_600_000, merge: null, copyFolder: null, ...${more}
}`;
const MERGE = (number) => `{
  repository: "atelier/portail", number: ${number}, head: "abc${number}", method: "squash",
  question: "Fusionner la pull request #${number} dans « main » ?",
  detail: "Ses commits n’en font plus qu’un dans « main », sur GitHub. La branche reste."
}`;
/** GitHub: what is merged is no longer listed; #19 is refused. */
const GITHUB = `(() => {
  const items = [
    ${PULL(21, "Recherche sans accents ni majuscules", `{ stateLabel: "Prête à fusionner", merge: ${MERGE(21)}, copyFolder: "/copies/recherche" }`)},
    ${PULL(19, "Retard des tournées affiché sur la carte, avec une couleur par véhicule et le nom du chauffeur au survol", `{ stateLabel: "Approuvée", merge: ${MERGE(19)} }`)},
    ${PULL(18, "Bandeau de retard", `{ stateLabel: "Vérifications en échec", isBlocked: true, at: Date.now() - 26 * 3_600_000 }`)},
    ${PULL(17, "Export PDF", `{ stateLabel: "Brouillon", at: Date.now() - 3 * 86_400_000 }`)},
    ${PULL(4, "Essai d’une autre carte", `{ stateLabel: "En conflit", isBlocked: true, at: Date.now() - 60 * 86_400_000 }`)},
  ];
  let merged = [];
  return {
    pull_requests: () => ({ isAvailable: true, items: items.filter((item) => !merged.includes(item.number)) }),
    merge_pull_request: ({ merge }) => {
      if (merge.number === 19) throw "GitHub a refusé : la branche a changé depuis.";
      merged = [...merged, merge.number];
      return null;
    },
    remove_merged_copy: () => "La copie et sa branche « recherche » sont supprimées.",
  };
})()`;
const LINEAR = `{ ...${GITHUB}, wrapup_writes_issues: true }`;

const PLAN = `{
  sessionId: null, kind: "plan_five_hours", since: 1,
  sentence: "À ce rythme, la limite de 5 heures sera atteinte vers 16 h 40, une heure avant de repartir à zéro."
}`;
/** The plan's alert needs the usage of a real account; the session's is the core's own. */
const ALERTS = `(() => {
  let plan = [${PLAN}];
  const server = (command, args = {}) =>
    fetch("/bench/invoke/" + command, {
      method: "POST",
      headers: { "x-mirador-bench": "1", "content-type": "application/json" },
      body: JSON.stringify(args),
    }).then((answer) => answer.json());
  return {
    wrapup_writes_issues: true,
    alerts: async () => [...(await server("alerts")), ...plan],
    dismiss_alert: ({ alert }) => {
      if (alert.sessionId === null) plan = [];
      return null;
    },
  };
})()`;

export const SCENES = [
  {
    name: "wrapup",
    height: 900,
    answers: LINEAR,
    play: async (view, bench) => {
      await openPage(view, bench);
      await view.click("css=.mi-content .mi-wrapup-fold");
    },
  },
  { name: "wrapup-narrow", width: 760, height: 900, answers: LINEAR, play: openPage },
  { name: "wrapup-wide", width: 2200, height: 1100, answers: GITHUB, play: openPage },
  {
    name: "wrapup-unpublished",
    answers: GITHUB,
    play: async (view, bench) => {
      await openPage(view, bench);
      await view.click("css=#non-publie .mi-wrapup-fold");
      await shows(view, "1 commit à pousser");
      await view.evaluate("document.querySelector('.mi-wrapup-work:last-child').scrollIntoView({ block: 'end' })");
    },
  },
  {
    // The bench's `gh` is signed out: what the core says of it, not an answer made up here.
    name: "wrapup-signed-out",
    height: 1000,
    play: async (view, bench) => {
      await openPage(view, bench);
      await shows(view, "gh auth login");
      await view.click("css=.mi-wrapup-text");
      await shows(view, "laissé derrière");
    },
  },
  {
    name: "wrapup-ticked",
    answers: GITHUB,
    play: async (view, bench) => {
      await openPage(view, bench);
      await view.click("css=.mi-wrapup-box[aria-label='Le bandeau de retard sur téléphone.']");
      await shows(view, "1 point validé");
      await view.click("1 point validé");
      await view.until("document.querySelector('.mi-wrapup-item.is-validated')", "the ticked item");
      // Kept by the core, not by the page.
      const groups = await bench.invoke("validations");
      same(groups.flatMap((g) => g.items.filter((i) => i.isValidated)).length, 1, "ticked");
    },
  },
  {
    name: "wrapup-reply",
    answers: GITHUB,
    play: async (view, bench) => {
      await openPage(view, bench);
      await view.click("Répondre");
      await view.until("document.querySelector('textarea')?.value.length > 10", "the draft");
    },
  },
  {
    name: "wrapup-merge",
    answers: GITHUB,
    play: async (view, bench) => {
      await openPage(view, bench);
      await view.click("css=.mi-wrapup-pull .mi-btn");
      await shows(view, "Fusionner la pull request #21");
      same(await view.evaluate("benchCalls.filter(([name]) => name === 'merge_pull_request').length"), 0, "merged");
    },
  },
  {
    name: "wrapup-merged",
    answers: GITHUB,
    play: async (view, bench) => {
      await openPage(view, bench);
      const merge = async (row) => {
        await view.click(`css=.mi-wrapup-pull:nth-child(${row}) .mi-btn`);
        await view.until("document.querySelector('.mi-dialog')", "the question");
        await view.click("css=.mi-dialog .mi-btn--accent");
      };
      await merge(2);
      await shows(view, "GitHub a refusé");
      await merge(1);
      await view.click("Supprimer la copie");
      await shows(view, "sont supprimées");
    },
  },
  {
    name: "wrapup-empty",
    height: 620,
    answers: "{ validations: [], work_left: [], pull_requests: { isAvailable: false, items: [] } }",
    play: async (view) => {
      await view.click("Suivi");
      await shows(view, "Tout est publié");
    },
  },
  {
    name: "wrapup-queue",
    height: 900,
    play: async (view, bench) => {
      await openProject(view, bench);
      const tools = "document.querySelector('.mi-tasks-row:nth-child(2) .mi-tasks-tools')";
      await view.until(`getComputedStyle(${tools}).opacity === "0"`, "the tools hidden");
      await view.sleep(300);
      await view.hover("css=.mi-tasks-row:nth-child(2) .mi-tasks-text");
      await view.until(`getComputedStyle(${tools}).opacity === "1"`, "the tools under the pointer");
      // The picture forgets the pointer, not the keyboard.
      await view.evaluate(`${tools}.children[1].focus({ focusVisible: true })`);
    },
  },
  { name: "wrapup-queue-narrow", width: 760, height: 900, play: openProject },
  {
    name: "wrapup-queue-edit",
    height: 900,
    play: async (view, bench) => {
      await openProject(view, bench);
      // A new one, moved first with the buttons, then changed.
      await view.click("css=.mi-tasks-row.is-field textarea");
      await view.type("Relire les textes");
      await view.press("Enter");
      await view.until("document.querySelectorAll('.mi-tasks-row').length === 5", "the new task");
      await view.hover("css=.mi-tasks-row:nth-child(4)");
      await view.click("css=.mi-tasks-row:nth-child(4) [aria-label='Monter']");
      await view.until("document.querySelectorAll('.mi-tasks-text')[2].innerText === 'Relire les textes'", "moved up");
      await view.until("document.activeElement?.getAttribute('aria-label') === 'Monter'", "the focus kept");
      await view.rightClick("Relire les textes");
      await view.click("Placer en premier");
      await view.until("document.querySelector('.mi-tasks-text').innerText === 'Relire les textes'", "first");
      await view.click("css=.mi-tasks-row:nth-child(1) [aria-label='Modifier']");
      await view.type(" de l’accueil");
      await view.press("Enter");
      await view.until("document.querySelectorAll('.mi-tasks-row.is-field').length === 1", "kept");
      same((await queue(view))[0], "Relire les textes de l’accueil", "the task");
      await view.click("css=.mi-tasks-row:nth-child(2) [aria-label='Modifier']");
      await view.click("css=.mi-tasks-row.is-field:last-child textarea");
      await view.type("Une autre tâche,");
      await view.press("Enter", { shift: true });
      await view.type("sur deux lignes");
    },
  },
  {
    name: "wrapup-queue-menu",
    height: 900,
    play: async (view, bench) => {
      await openProject(view, bench);
      await view.rightClick("css=.mi-tasks-row:nth-child(2) .mi-tasks-text");
      await view.until("document.querySelector('.mi-pointer-menu')", "the menu");
    },
  },
  {
    name: "wrapup-queue-remove",
    height: 900,
    play: async (view, bench) => {
      await openProject(view, bench);
      const ask = () => view.click("css=.mi-tasks-row:nth-child(3) [aria-label='Retirer de la file']");
      await ask();
      await view.click("Retirer");
      await view.until("document.querySelectorAll('.mi-tasks-row').length === 3", "one less");
      await view.click("css=.mi-tasks-row:nth-child(1) [aria-label='Retirer de la file']");
      await shows(view, "Retirer cette tâche de la file ?");
    },
  },
  {
    name: "wrapup-alerts",
    height: 900,
    answers: ALERTS,
    play: async (view, bench) => {
      await fresh(view, bench);
      await shows(view, "À ce rythme");
    },
  },
  { name: "wrapup-alerts-narrow", width: 760, height: 900, answers: ALERTS, play: fresh },
  {
    // With the editor's column: « Ignorer » and « Lancer » start where its words do.
    name: "wrapup-alerts-wide",
    width: 1500,
    height: 900,
    answers: ALERTS,
    play: async (view, bench) => {
      await fresh(view, bench);
      await view.until(
        `(() => {
          const start = (node) => {
            const words = document.createRange();
            words.selectNodeContents(node);
            return Math.round(words.getBoundingClientRect().left);
          };
          const table = document.querySelector(".mi-table--sessions");
          const editors = [...table.querySelectorAll(".mi-table-row:not(.mi-table-head) .mi-cell.is-wide:last-child")];
          const buttons = [...table.querySelectorAll(".mi-note > .mi-btn")];
          return buttons.length >= 2 && editors.length > 0 && buttons.every((b) => start(b) === start(editors[0]));
        })()`,
        "the notes' buttons under the editor's name",
      );
    },
  },
  {
    name: "wrapup-alerts-menu",
    height: 900,
    answers: ALERTS,
    play: async (view, bench) => {
      await fresh(view, bench);
      await view.click("css=.mi-notes .mi-btn");
      await view.until("!document.querySelector('.mi-notes')", "the plan's alert gone");
      await view.rightClick("css=.mi-table .mi-note-text");
      await shows(view, "Créer une issue Linear…");
    },
  },
  {
    name: "wrapup-alert-opens",
    play: async (view, bench) => {
      await fresh(view, bench);
      await view.click("css=.mi-table button.mi-note-text");
      await view.until("document.querySelector('.mi-chat-main')", "the conversation");
      await shows(view, "Je commence par les couleurs");
    },
  },
  {
    name: "wrapup-issue",
    answers: `(() => {
      const kept = (draft) => { window.benchDraft = draft; return draft; };
      return {
        ...${linear()},
        ...${LINEAR},
        linear_draft_from_validation: ({ text, project }) => kept({ title: text, description: project }),
      };
    })()`,
    play: async (view, bench) => {
      await openPage(view, bench);
      // Linear's logo and « Répondre » : as tall, on the same line.
      const heights = await view.evaluate(
        `[...document.querySelector(".mi-wrapup-actions").children]
          .map((button) => button.getBoundingClientRect())
          .map(({ top, height }) => top + " " + height)
          .join("|")`,
      );
      const [issue, reply] = heights.split("|");
      same(issue, reply, "the two buttons' place");
      await view.click("css=.mi-wrapup-item .mi-chip.is-icon");
      await view.until("window.benchDraft?.description.length > 0", "the issue's draft");
      await view.until("document.querySelector('.mi-linear-panel.is-new textarea')?.value !== ''", "its title");
      await view.until("document.activeElement?.value === window.benchDraft.description", "the description to go on");
      await view.sleep(300);
    },
  },
  {
    name: "wrapup-launch",
    play: async (view, bench) => {
      const { invoke } = bench;
      await fresh(view, bench);
      try {
        await view.until("document.querySelector('.mi-note .mi-btn')", "the next task");
        await view.sleep(200);
        await view.click("Lancer");
        await view.until("document.querySelector('.mi-chat-main')", "the conversation");
        await shows(view, "Bien reçu : « Exporter les tournées");
        same((await invoke("queued_tasks")).length, 2, "left in the queue");
      } finally {
        const { snapshot } = await invoke("get_state");
        const started = snapshot.sessions.filter((s) => !Object.values(SESSIONS).includes(s.sessionId));
        for (const session of started) await invoke("stop_hosted", { sessionId: session.sessionId }).catch(() => {});
      }
    },
  },
  {
    // For good: after every scene that shows this alert.
    name: "wrapup-dismissed",
    schemes: ["dark"],
    play: async (view, bench) => {
      await fresh(view, bench);
      await view.click("Ignorer");
      await view.until("document.querySelectorAll('.mi-table--sessions .mi-note').length === 1", "the alert gone");
      same((await bench.invoke("alerts")).length, 0, "alerts");
    },
  },
];
