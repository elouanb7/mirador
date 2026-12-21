// The scenes of « À relire » and « Publier » (see ../scenes.mjs). Two more finished tasks than the
// world's: one done in a real isolated copy of « portail » (a commit, then files not committed yet),
// one with every kind of check. git runs for real, a local folder standing for the remote; what
// would ask GitHub or Linear is answered by the scene.
import { execFileSync, spawn } from "node:child_process";
import {
  appendFileSync,
  chmodSync,
  existsSync,
  mkdirSync,
  readFileSync,
  realpathSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { dirname, join } from "node:path";
import { result, says, SESSIONS, transcript, user, uses } from "../world.mjs";

const COPY = "11111111-0000-4000-8000-000000000005";
const CHECKS = "11111111-0000-4000-8000-000000000006";
const PROMPTS = {
  [SESSIONS.search]: "La recherche doit ignorer les accents.",
  [COPY]: "Ajoute l’export des tournées en PDF.",
  [CHECKS]: "Les pièces jointes dépassent parfois la taille permise.",
};

// MARK: The fixture

const write = (path, text) => {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, text);
};
const git = (world, folder, ...args) =>
  execFileSync("git", args, { cwd: folder, env: world.env, stdio: "pipe" }).toString();

function talk(world, id, folder, startedAgo, lines) {
  const project = join(world.env.CLAUDE_CONFIG_DIR, "projects", folder.replace(/[^A-Za-z0-9]/g, "-"));
  const texts = transcript(id, folder, Date.now() - startedAgo * 60_000, lines);
  write(join(project, `${id}.jsonl`), texts.map((line) => JSON.stringify(line)).join("\n") + "\n");
  world.talks[id] = [folder, join(project, `${id}.jsonl`)];
}

/** One of Claude Code's hooks, once it is taken. */
const tell = (world, id, name, more = {}) =>
  new Promise((resolve) => {
    const [cwd, transcript_path] = world.talks[id];
    const child = spawn(world.hook, [], { env: world.env, stdio: ["pipe", "ignore", "inherit"] });
    child.on("exit", resolve);
    child.stdin.end(JSON.stringify({ hook_event_name: name, session_id: id, cwd, transcript_path, ...more }));
  });

/** The copy as Mirador makes one: a worktree on its branch, its record beside it. */
function makeCopy(world) {
  const { portal } = world.folders;
  const project = join(realpathSync(world.root), "copies", "portail");
  const folder = join(project, "export-des-tournees");
  if (existsSync(folder)) return folder;
  write(join(project, ".mirador-repository"), `${portal}\n`);
  git(world, portal, "worktree", "add", "-q", "--no-track", "-b", "mirador/export-des-tournees", folder, "main");
  const record = { repository: portal, branch: "mirador/export-des-tournees", base: "main", start_in: "" };
  write(`${folder}.json`, JSON.stringify({ ...record, title: PROMPTS[COPY], created_at: Date.now() }));
  // The remote is a folder of the bench: nothing leaves this machine.
  const remote = join(world.root, "remote.git");
  git(world, portal, "init", "-q", "--bare", remote);
  git(world, portal, "remote", "add", "origin", remote);
  git(world, portal, "push", "-q", "origin", "main");

  write(join(folder, "src", "export", "page.ts"), PAGE);
  git(world, folder, "add", "-A");
  git(world, folder, "commit", "-qm", "Mise en page des tournées");
  write(join(folder, "src", "export", "tours.ts"), EXPORT);
  write(join(folder, "README.md"), "# portail\n\nL’export des tournées : `pnpm export --jour 2026-12-21`.\n");
  return folder;
}

/** Every finished task to review again, whatever the scenes before did. */
async function finished(world, invoke) {
  if (!world.talks[COPY]) {
    const { notebook } = world.folders;
    talk(world, COPY, makeCopy(world), 64, EXPORT_TALK);
    talk(world, CHECKS, notebook, 41, CHECKS_TALK(notebook));
    write(join(notebook, "src", "attachments.ts"), ATTACHMENTS);
    for (const id of [COPY, CHECKS]) await tell(world, id, "SessionStart", { source: "startup" });
  }
  const isReady = async () => {
    const { sessions } = (await invoke("get_state")).snapshot;
    return Object.keys(PROMPTS).filter((id) => sessions.find((s) => s.sessionId === id)?.state !== "review");
  };
  for (const id of await isReady()) {
    await tell(world, id, "UserPromptSubmit", { prompt: PROMPTS[id] });
    await tell(world, id, "Stop");
  }
  for (let i = 0; i < 100 && (await isReady()).length > 0; i++) await new Promise((next) => setTimeout(next, 50));
}

/** What the scenes here added to the world, taken back: the scenes after find it as it was. */
async function cleanUp(world) {
  const { portal, notebook } = world.folders;
  const copy = makeCopy(world);
  for (const id of [COPY, CHECKS]) {
    await tell(world, id, "SessionEnd");
    rmSync(world.talks[id][1]);
    delete world.talks[id];
  }
  git(world, portal, "worktree", "remove", "--force", copy);
  git(world, portal, "branch", "-D", "mirador/export-des-tournees");
  git(world, portal, "remote", "remove", "origin");
  rmSync(join(portal, ".git", "hooks", "pre-commit"), { force: true });
  for (const path of [dirname(copy), join(world.root, "remote.git"), join(notebook, "src")])
    rmSync(path, { recursive: true, force: true });
}

/** A click on the element of these holding this text. */
const pick = (view, css, text) =>
  view.evaluate(
    `[...document.querySelectorAll(${JSON.stringify(css)})].find((e) => e.textContent.includes(${JSON.stringify(text)})).click()`,
  );

/** The page, on the task whose title holds this. */
async function open(view, world, invoke, title) {
  await finished(world, invoke);
  await pick(view, ".mi-side .mi-nav", "À relire");
  await view.until("document.querySelectorAll('.mi-review-task').length === 3", "the three tasks");
  await pick(view, ".mi-review-task", title);
  await view.until(
    `document.querySelector('.mi-review-title')?.textContent.includes(${JSON.stringify(title)}) && document.querySelector('.mi-review-files, .mi-review-diff')`,
    `the sheet of « ${title} »`,
  );
}

/** Nothing is wider than its place, whatever the window: only a file's lines scroll sideways. */
const fits = (view) =>
  view.until(
    `[document.documentElement, ...document.querySelectorAll('.mi-main, .mi-review-page, .mi-review-detail, .mi-review-file')]
      .every((e) => e.scrollWidth <= e.clientWidth + 1)`,
    "a page that fits its window",
  );
const has = (view, css, text) =>
  view.until(
    `[...document.querySelectorAll(${JSON.stringify(css)})].some((e) => (e.value ?? e.textContent).includes(${JSON.stringify(text)}))`,
    `« ${text} » in ${css}`,
  );
const count = (view, css, n) =>
  view.until(`document.querySelectorAll(${JSON.stringify(css)}).length === ${n}`, `${n} × ${css}`);
const showing = (view, css, block = "start") =>
  view.evaluate(`document.querySelector(${JSON.stringify(css)}).scrollIntoView({ block: ${JSON.stringify(block)} })`);

/** « Commenter la ligne » on the first line with this text, then the words, then ↩. */
async function commentLine(view, code, text) {
  await view.evaluate(
    `[...document.querySelectorAll('.mi-review-line')].find((e) => e.textContent.includes(${JSON.stringify(code)})).querySelector('[data-action=comment]').click()`,
  );
  await view.until("document.activeElement.matches('.mi-review-note-field')", "the comment's field");
  await view.type(text);
}

/** A file of the copy to commit, and the project's hook. */
function changeSomething(world, hook) {
  const path = join(world.folders.portal, ".git", "hooks", "pre-commit");
  write(path, hook);
  chmodSync(path, 0o755);
  write(join(makeCopy(world), "README.md"), `# portail\n\nEssai de ${new Date().toISOString()}.\n`);
}

/** « Publier », from the button at the top of the sheet. */
async function goToPublish(view) {
  await view.click("Publier");
  await view.until("document.querySelector('.mi-publish')", "« Publier »");
  await view.sleep(600);
}

/** What GitHub would say of the copy, and of its pull request as it goes: open, then merged once
 *  « Fusionner » was confirmed. `gh` never runs. */
const GITHUB = ({ pullRequest = "null", uncommitted = true } = {}) => `(() => {
  const merge = {
    repository: "atelier/portail", number: 48, head: "abc", method: "squash",
    question: "Fusionner la pull request n° 48 dans main ?",
    detail: "Export des tournées en PDF. Ses commits sont réunis en un seul.",
  };
  const open = {
    number: 48, title: "Export des tournées en PDF", url: "https://github.com/atelier/portail/pull/48",
    head: "abc", stage: "open", stateLabel: "Vérifications réussies", isBlocked: false, merge,
  };
  window.benchPullRequest = ${pullRequest};
  return {
    session_publication: ({ sessionId }) => sessionId !== "${COPY}" ? null : {
      folder: "/copies/portail/export-des-tournees", branch: "mirador/export-des-tournees", base: "main", head: "abc",
      stateLabel: ${uncommitted} ? "2 fichiers non commités · 1 commit à pousser" : "Tout est poussé",
      hasUncommitted: ${uncommitted}, hasCommits: true, hasUnpushed: ${uncommitted}, canPush: true, onGithub: true,
      blocked: null,
      warnings: ${uncommitted} ? ["Le commit prendrait .env.local, qui ressemble à un fichier de secrets."] : [],
      title: "Ajoute l’export des tournées en PDF.",
    },
    copy_pull_request: () => window.benchPullRequest,
    merge_copy_pull_request: () => {
      window.benchPullRequest = { ...open, stage: "merged", stateLabel: "Fusionnée", merge: null };
      return null;
    },
    remove_merged_copy: () => "La copie et sa branche mirador/export-des-tournees sont supprimées.",
    open_link: () => null,
  };
})()`;
const OPEN_PULL_REQUEST = "open";
const called = (command) => `window.benchCalls.some(([name]) => name === "${command}")`;

// MARK: The scenes

export const SCENES = [
  {
    name: "review",
    play: async (view, { invoke, world }) => {
      await open(view, world, invoke, "La recherche");
      await has(view, ".mi-review-check", "31 passed (31)");
      await fits(view);
    },
  },
  {
    name: "review-checks",
    height: 1500,
    play: async (view, { invoke, world }) => {
      await open(view, world, invoke, "pièces jointes");
      await count(view, ".mi-review-check", 3);
      await view.click("1 vérification plus ancienne, refaite depuis");
      await count(view, ".mi-review-check", 4);
      await fits(view);
    },
  },
  {
    // The copy as git has it, then what the conversation alone changed.
    name: "review-copy",
    height: 1500,
    play: async (view, { invoke, world }) => {
      await open(view, world, invoke, "l’export");
      await has(view, ".mi-review-file-name", "README.md");
      await count(view, ".mi-review-file", 3);
      await view.click("Dernière demande");
      await count(view, ".mi-review-file", 1);
      await view.click("Toute la conversation");
      await count(view, ".mi-review-file", 2);
      await view.click("Toute la copie");
      await count(view, ".mi-review-file", 3);
      await fits(view);
    },
  },
  {
    // Folded, unfolded, the end of a long one, then a file and a line opened in the editor.
    name: "review-files",
    height: 1300,
    play: async (view, { invoke, world }) => {
      await open(view, world, invoke, "l’export");
      await count(view, ".mi-review-diff", 3);
      await view.click("css=.mi-review-file:first-child .mi-review-file-toggle");
      await count(view, ".mi-review-diff", 2);
      await pick(view, ".mi-chat-card-foot", "de plus dans la modification");
      await count(view, ".mi-chat-card-foot", 0);
      await view.click("css=.mi-review-file:first-child .mi-chat-icon-btn");
      await pick(view, ".mi-review-file:last-child [data-action=open]", "");
      const calls = await view.evaluate(
        "JSON.stringify(window.benchCalls.filter(([name]) => name === 'open_session_file').map(([, a]) => a))",
      );
      const [file, line] = JSON.parse(calls);
      if (!file.path.endsWith("README.md") || file.position !== 2 || line.position !== 1 || !line.text)
        throw new Error(`the editor got ${calls}`);
      await view.evaluate("document.querySelectorAll('.mi-review-diff')[1].querySelector('[tabindex=\"0\"]').focus()");
      await view.press("ArrowDown");
      await view.until(
        "document.activeElement === document.querySelectorAll('.mi-review-diff')[1].querySelectorAll('[data-action=comment]')[1]",
        "the next line, from the keyboard",
      );
      await showing(view, ".mi-review-files");
      await view.hover("css=.mi-review-line.is-added:nth-child(1)");
      await fits(view);
    },
  },
  {
    name: "review-comment",
    height: 1200,
    play: async (view, { invoke, world }) => {
      await open(view, world, invoke, "l’export");
      await commentLine(view, "const ROW", "Lire la hauteur");
      await view.press("Enter");
      await view.click("Modifier");
      await view.type(" dans la police.");
      await view.press("Enter");
      await has(view, ".mi-review-note-text", "Lire la hauteur dans la police.");
      await view.click("css=.mi-review-file:last-child .mi-review-chip");
      await view.type("À découper.");
      await view.press("Enter");
      await count(view, ".mi-review-note-text", 2);
      await pick(view, ".mi-review-notes .mi-btn", "Supprimer");
      await count(view, ".mi-review-note-text", 1);
      await commentLine(view, "HEADERS", "rien");
      await view.press("Escape");
      await count(view, ".mi-review-note", 1);
      // Another page, and back: nothing written is lost.
      await pick(view, ".mi-side .mi-nav", "Activité");
      await pick(view, ".mi-side .mi-nav", "À relire");
      await has(view, ".mi-review-bar", "1 commentaire");
      await commentLine(view, "document.heading", "Le véhicule et le jour");
      await fits(view);
    },
  },
  {
    // The session is in an editor: the comments open a new conversation, in its field only.
    name: "review-message",
    play: async (view, { invoke, world }) => {
      await open(view, world, invoke, "La recherche");
      await commentLine(view, "plain(client.name)", "Et si le nom est vide ?");
      await view.press("Enter");
      await view.click("Préparer le message");
      await has(view, "textarea", "Et si le nom est vide ?");
      await count(view, ".mi-review-bar", 0);
    },
  },
  {
    name: "review-issue",
    answers:
      "{ review_writes_issues: true, review_issue_draft: ({ comments }) => ({ title: comments[0].text, description: '' }) }",
    play: async (view, { invoke, world }) => {
      await open(view, world, invoke, "La recherche");
      await commentLine(view, "if (!wanted)", "Prévenir quand rien n’est tapé.");
      await view.press("Enter");
      await showing(view, ".mi-review-files", "center");
      await view.click("Créer une issue");
      await view.until(called("review_issue_draft"), "the issue's draft");
    },
  },
  {
    // For real, up to a remote that is a folder: the project's hook refuses, then lets go.
    name: "review-publish-hook",
    play: async (view, { invoke, world }) => {
      await finished(world, invoke);
      changeSomething(world, HOOK(1));
      await open(view, world, invoke, "l’export");
      await goToPublish(view);
      await view.click("Commiter et pousser");
      await has(view, ".mi-publish-output", "1 problem");
      await view.until("document.querySelector('.mi-publish-failure')", "why it failed");
      await fits(view);
    },
  },
  {
    name: "review-publish-done",
    play: async (view, { invoke, world }) => {
      await finished(world, invoke);
      changeSomething(world, HOOK(0));
      await open(view, world, invoke, "l’export");
      await goToPublish(view);
      await view.click("css=.mi-publish-input");
      await view.press("a", { ctrl: true });
      await view.evaluate("document.activeElement.select()");
      await view.type("Export des tournées en PDF");
      await view.click("Commiter et pousser");
      await count(view, ".mi-publish-step.is-done", 2);
      await view.click("Voir la sortie");
      const said = git(
        world,
        join(world.root, "remote.git"),
        "log",
        "--format=%s",
        "-1",
        "mirador/export-des-tournees",
      );
      if (said.trim() !== "Export des tournées en PDF") throw new Error(`the remote has « ${said} »`);
      await showing(view, ".mi-publish", "end");
      await fits(view);
    },
  },
  {
    name: "review-publish-form",
    height: 900,
    answers: GITHUB(),
    play: async (view, { invoke, world }) => {
      await open(view, world, invoke, "l’export");
      await goToPublish(view);
      await has(view, ".mi-publish-send", "ouvrir la pull request");
      await view.click("Ouvrir en brouillon");
      await view.click("S’arrêter avant");
      await fits(view);
    },
  },
  {
    // Under way: each step, what the hooks say, « Arrêter ».
    name: "review-publish-running",
    answers: `Object.assign(${GITHUB()}, {
      publish_copy: () => new Promise(() => {}),
      publish_progress: () => ({
        steps: [{ label: "Commit", state: "done" }, { label: "Push", state: "running" }, { label: "Pull request", state: "waiting" }],
        output: ["pre-push : pnpm test", "Test Files  12 passed (14)"], running: true, failure: null,
      }),
      cancel_publish: () => null,
    })`,
    play: async (view, { invoke, world }) => {
      await open(view, world, invoke, "l’export");
      await goToPublish(view);
      await pick(view, ".mi-publish-send .mi-btn", "ouvrir la pull request");
      await has(view, ".mi-publish-last", "12 passed");
      await view.click("Arrêter");
      await view.until(called("cancel_publish"), "the order to stop");
      await showing(view, ".mi-publish", "end");
      await fits(view);
    },
  },
  {
    name: "review-publish-merge",
    answers: GITHUB({ pullRequest: OPEN_PULL_REQUEST, uncommitted: false }),
    play: async (view, { invoke, world }) => {
      await open(view, world, invoke, "l’export");
      await goToPublish(view);
      await view.click("Fusionner");
      await has(view, "[role=dialog], [role=alertdialog]", "Fusionner la pull request n° 48 dans main ?");
      if (await view.evaluate(called("merge_copy_pull_request"))) throw new Error("merged without its question");
    },
  },
  {
    name: "review-publish-merged",
    answers: GITHUB({ pullRequest: OPEN_PULL_REQUEST, uncommitted: false }),
    play: async (view, { invoke, world }) => {
      await open(view, world, invoke, "l’export");
      await goToPublish(view);
      await view.click("Fusionner");
      await view.click("css=[role=alertdialog] .mi-btn:last-child, [role=dialog] .mi-btn:last-child");
      await view.until(called("merge_copy_pull_request"), "the merge");
      await has(view, ".mi-publish-pr", "Fusionnée");
      await fits(view);
    },
  },
  {
    name: "review-publish-removed",
    answers: GITHUB({
      pullRequest: "{ ...open, stage: 'merged', stateLabel: 'Fusionnée', merge: null }",
      uncommitted: false,
    }),
    play: async (view, { invoke, world }) => {
      await open(view, world, invoke, "l’export");
      await goToPublish(view);
      await view.click("Supprimer la copie");
      await has(view, ".mi-review-detail .mi-help", "sont supprimées");
      await fits(view);
    },
  },
  {
    name: "review-narrow",
    width: 760,
    height: 1500,
    answers: GITHUB(),
    play: async (view, { invoke, world }) => {
      await open(view, world, invoke, "l’export");
      await commentLine(view, "const ROW", "Lire la hauteur dans la police du document plutôt que de l’écrire ici.");
      await view.press("Enter");
      await showing(view, ".mi-review-note", "center");
      await fits(view);
    },
  },
  {
    name: "review-narrow-publish",
    width: 760,
    answers: GITHUB({ pullRequest: OPEN_PULL_REQUEST }),
    play: async (view, { invoke, world }) => {
      await open(view, world, invoke, "l’export");
      await goToPublish(view);
      await fits(view);
    },
  },
  {
    name: "review-narrow-tasks",
    width: 760,
    play: async (view, { invoke, world }) => {
      await open(view, world, invoke, "l’export");
      await view.click("css=.mi-review-menu .mi-btn");
      await count(view, "[role^=menuitem]", 3);
      await fits(view);
    },
  },
  {
    name: "review-wide",
    query: { os: "windows" },
    width: 2200,
    height: 1200,
    play: async (view, { invoke, world }) => {
      await open(view, world, invoke, "l’export");
      await fits(view);
    },
  },
  {
    // Mirador runs the session: the comments, then the text to publish, are drafts in its field.
    name: "review-hosted",
    play: async (view, { invoke, world }) => {
      await finished(world, invoke);
      await tell(world, COPY, "SessionEnd");
      await invoke("continue_in_mirador", { sessionId: COPY });
      await view.sleep(1500);
      await open(view, world, invoke, "l’export");
      await commentLine(view, "const ROW", "Lire la hauteur dans la police.");
      await view.press("Enter");
      await has(view, ".mi-review-bar", "Réunis en un message dans la conversation");
      await view.click("Préparer le message");
      await has(view, "textarea", "Lire la hauteur dans la police.");
    },
  },
  {
    // The text asked of the agent: a draft, that the user sends; the answer has none.
    name: "review-ask",
    answers: GITHUB(),
    play: async (view, { invoke, world }) => {
      await open(view, world, invoke, "l’export");
      await goToPublish(view);
      const before = readFileSync(world.talks[COPY][1], "utf8");
      await view.click("Demander le texte à l’agent");
      await has(view, "textarea", "Propose le texte pour publier ce travail");
      if (readFileSync(world.talks[COPY][1], "utf8") !== before) throw new Error("sent without the user");
      await view.press("Enter");
      await has(view, ".mi-chat-layer", "Bien reçu");
      await view.press("k", { ctrl: true });
      await has(view, ".mi-publish-note", "L’agent a répondu sans proposer de texte.");
      await fits(view);
    },
  },
  {
    // The answer has the text: it takes the place of what the user did not write.
    name: "review-proposed",
    height: 900,
    answers: GITHUB(),
    play: async (view, { invoke, world }) => {
      await finished(world, invoke);
      const [folder, path] = world.talks[COPY];
      const asked = await invoke("publish_text_request", { base: "main" });
      const lines = transcript(COPY, folder, Date.now(), [user(asked), says(PROPOSED)]);
      appendFileSync(path, lines.map((line) => `${JSON.stringify(line)}\n`).join(""));
      await tell(world, COPY, "UserPromptSubmit", { prompt: asked });
      await tell(world, COPY, "Stop");
      await open(view, world, invoke, "l’export");
      await goToPublish(view);
      await has(view, ".mi-publish-input", "Une page A4 par véhicule");
      if (await view.evaluate("document.body.textContent.includes('Reprendre le texte')"))
        throw new Error("nothing to take back yet");
      await view.click("css=.mi-publish-field:nth-of-type(2) .mi-publish-input");
      await view.type(" (1/2)");
      await has(view, ".mi-publish-line", "Reprendre le texte de l’agent");
      await showing(view, ".mi-publish", "end");
      await fits(view);
    },
  },
  {
    // « Marquer comme relu », one after the other.
    name: "review-empty",
    play: async (view, { invoke, world }) => {
      await invoke("stop_hosted", { sessionId: COPY }).catch(() => undefined);
      await open(view, world, invoke, "La recherche");
      for (const left of [2, 1, 0]) {
        await view.click("Marquer comme relu");
        await count(view, ".mi-review-task", left);
      }
      await has(view, ".mi-panel-title", "Rien à relire");
      await fits(view);
      await cleanUp(world);
    },
  },
];

/** The project's hook: `pnpm lint`, that finds something or not. */
const HOOK = (code) => `#!/bin/sh
echo "pre-commit : eslint src"
${code ? 'echo "src/export/tours.ts"; echo "  6:7  error  HEADERS is never used"; echo "1 problem (1 error, 0 warnings)"' : 'echo "0 problem"'}
exit ${code}
`;

// MARK: What the agent wrote

const PROPOSED = `<commit>
Export des tournées en PDF

Une page A4 par véhicule, les retards d’abord.
</commit>
<pull-request-title>Export des tournées en PDF</pull-request-title>
<pull-request-body>
Le chauffeur part avec sa feuille du matin.

- Une page A4 par véhicule
- Les tournées en retard en premier, l’adresse en entier
</pull-request-body>`;

const PAGE = `/** One page of the export, in points. */
export const PAGE = { width: 595, height: 842, margin: 36 };

export function lines(height: number): number {
  return Math.floor((PAGE.height - 2 * PAGE.margin) / height);
}
`;
const EXPORT = `import { PAGE, lines } from "./page";
import type { Tour } from "../tours";

const ROW = 18;
const HEADERS = ["Heure", "Client", "Adresse", "Retard"];

/** The day's tours, one page a vehicle, the late ones first: what the driver takes in the morning, with the address in full. */
export function exportTours(tours: Tour[], day: Date): Document {
  const document = new Document({ title: \`Tournées du \${day.toLocaleDateString("fr-FR", { weekday: "long", day: "numeric", month: "long" })}\` });
  for (const [vehicle, rows] of byVehicle(tours)) {
    for (const page of pages(rows)) {
      document.page(PAGE);
      document.heading(vehicle);
      document.table(HEADERS, page.map(row));
    }
  }
  return document;
}

function byVehicle(tours: Tour[]): Map<string, Tour[]> {
  const groups = new Map<string, Tour[]>();
  for (const tour of tours) {
    const group = groups.get(tour.vehicle) ?? [];
    group.push(tour);
    groups.set(tour.vehicle, group);
  }
  for (const group of groups.values()) {
    group.sort((a, b) => b.delay - a.delay || a.time - b.time);
  }
  return groups;
}

function pages(rows: Tour[]): Tour[][] {
  const size = lines(ROW) - 2;
  const result: Tour[][] = [];
  for (let start = 0; start < rows.length; start += size) {
    result.push(rows.slice(start, start + size));
  }
  return result;
}

function row(tour: Tour): string[] {
  return [
    new Date(tour.time).toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" }),
    tour.client,
    tour.address,
    tour.delay > 0 ? \`\${tour.delay} min\` : "",
  ];
}
`;
const EXPORT_TALK = [
  user(PROMPTS[COPY]),
  uses("e1", "Write", { file_path: "src/export/page.ts", content: PAGE }),
  result("e1", "File created."),
  says("La mise en page est posée : une page A4 par véhicule."),
  user("Mets les tournées en retard en premier, et l’adresse en entier."),
  uses("e2", "Write", { file_path: "src/export/tours.ts", content: EXPORT }),
  result("e2", "File created."),
  uses("e3", "Bash", { command: "pnpm test export", description: "Lancer les tests de l’export" }),
  result("e3", " Test Files  2 passed (2)\n      Tests  14 passed (14)"),
  uses("e4", "Bash", { command: "pnpm tsc --noEmit", description: "Vérifier les types" }),
  result("e4", ""),
  says(
    "Les tournées en retard sont en tête de chaque page, l’adresse tient sur deux lignes.\n\n**Fait** : export PDF, une page par véhicule, les retards d’abord.\n**À valider** : imprimer la journée de demain.\n**Suite** : l’envoi du PDF au chauffeur.",
  ),
];
const ATTACHMENTS = `import { size } from "./files";

/** 25 Mo, as the mail server takes them. */
const LIMIT = 25 * 1024 * 1024;

export function fits(file: File): boolean {
  return size(file) <= LIMIT;
}
`;
/** A command that failed, as Claude Code writes it. */
const failed = (id, code, output) =>
  user([{ type: "tool_result", tool_use_id: id, content: `Exit code ${code}\n${output}`, is_error: true }]);
const CHECKS_TALK = (folder) => [
  user(PROMPTS[CHECKS]),
  uses("c0", "Bash", { command: "pnpm test attachments", description: "Lancer les tests" }),
  result("c0", " Test Files  4 passed (4)\n      Tests  31 passed (31)"),
  uses("c1", "Edit", {
    file_path: join(folder, "src", "attachments.ts"),
    old_string: "const LIMIT = 10_000_000;",
    new_string: "/** 25 Mo, as the mail server takes them. */\nconst LIMIT = 25 * 1024 * 1024;",
  }),
  result("c1", "The file has been updated.", {
    toolUseResult: {
      filePath: join(folder, "src", "attachments.ts"),
      structuredPatch: [
        {
          oldStart: 1,
          oldLines: 6,
          newStart: 1,
          newLines: 7,
          lines: [
            ' import { size } from "./files";',
            " ",
            "-const LIMIT = 10_000_000;",
            "+/** 25 Mo, as the mail server takes them. */",
            "+const LIMIT = 25 * 1024 * 1024;",
            " ",
            " export function fits(file: File): boolean {",
            "   return size(file) <= LIMIT;",
          ],
        },
      ],
    },
  }),
  uses("c2", "Bash", { command: "pnpm test", description: "Lancer les tests" }),
  failed("c2", 1, " Test Files  1 failed | 3 passed (4)\n      Tests  2 failed | 29 passed (31)"),
  uses("c3", "Bash", { command: "pnpm tsc --noEmit | tail -5", description: "Vérifier les types" }),
  result("c3", ""),
  uses("c4", "Bash", { command: "pnpm eslint src", description: "Relire le code" }),
  result("c4", ""),
  says(
    "La limite est passée à 25 Mo. Deux tests échouent encore : ils comparent avec l’ancienne taille.\n\nIl reste à décider si une pièce trop lourde est refusée ou réduite.",
  ),
];
