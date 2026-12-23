// The scenes of « Agents et tâches » (see ../scenes.mjs): a session at work with agents and
// background tasks of every kind and state, one that ended its own, written as Claude Code does; the
// real core reads them. The last ones only count what the panel asks (`answers`).
import { spawn } from "node:child_process";
import { appendFileSync, mkdirSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { result, says, SESSIONS, transcript, user, uses } from "../world.mjs";

/** Works, with agents and tasks. */
const BUSY = "11111111-0000-4000-8000-000000000007";
/** At rest, one task behind it. */
const CALM = "11111111-0000-4000-8000-000000000008";
const PROMPTS = {
  [BUSY]: "Refais l’écran des tournées avec la nouvelle carte.",
  [CALM]: "Exporte le carnet en Markdown.",
};
const MINUTE = 60_000;
const ago = (minutes) => new Date(Date.now() - minutes * MINUTE).toISOString();

// MARK: The fixture

const write = (path, text) => {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, text);
};
const jsonLines = (lines) => lines.map((line) => JSON.stringify(line)).join("\n") + "\n";
const projectOf = (folder) => folder.replace(/[^A-Za-z0-9]/g, "-");

/** Where a session's files are, and where its commands print. */
function placesOf(world, id, folder) {
  const project = projectOf(folder);
  const transcriptPath = join(world.env.CLAUDE_CONFIG_DIR, "projects", project, `${id}.jsonl`);
  return {
    transcript: transcriptPath,
    agents: join(dirname(transcriptPath), id, "subagents"),
    outputs: join(world.root, "tmp", `claude-${process.getuid?.() ?? 0}`, project, id, "tasks"),
  };
}

/** A command left running, its call and its result. */
function command(places, id, line, description, minutes) {
  const outputPath = join(places.outputs, `${id}.output`);
  return [
    { ...uses(`t-${id}`, "Bash", { command: line, description, run_in_background: true }), timestamp: ago(minutes) },
    {
      ...result(`t-${id}`, `Command running in background with ID: ${id}. Output is being written to: ${outputPath}.`),
      toolUseResult: { stdout: "", stderr: "", backgroundTaskId: id, backgroundOutputPath: outputPath },
      timestamp: ago(minutes),
    },
  ];
}
/** What Claude Code tells of a task: its end, what a monitor saw. */
const told = (id, minutes, status, summary, event = null) => ({
  ...user(
    `<task-notification>\n<task-id>${id}</task-id>\n` +
      (status ? `<status>${status}</status>\n` : "") +
      `<summary>${summary}</summary>\n${event ? `<event>${event}</event>\n` : ""}</task-notification>`,
  ),
  origin: { kind: "task-notification" },
  timestamp: ago(minutes),
});

/** An agent's two files. Its lines go from `from` to `to` minutes ago. */
function agent(places, folder, id, about, from, to, lines, tokens) {
  const texts = transcript(id.padEnd(36, "0"), folder, 0, lines).map((line, i) => {
    const step = lines.length > 1 ? (from - to) / (lines.length - 1) : 0;
    const usage = { input_tokens: 10, output_tokens: 90, cache_read_input_tokens: tokens - 100 };
    const message = line.type === "assistant" ? { ...line.message, model: about.answers, usage } : line.message;
    return { ...line, message, isSidechain: true, timestamp: ago(from - i * step) };
  });
  write(join(places.agents, `agent-${id}.jsonl`), jsonLines(texts));
  const { answers: _, ...meta } = about;
  const path = join(places.agents, `agent-${id}.meta.json`);
  write(path, JSON.stringify(meta));
  // Its description dates from its start.
  const start = new Date(Date.now() - from * MINUTE);
  utimesSync(path, start, start);
}

const LONG_COMMAND = `set -euo pipefail
for size in 320 640 1280; do
  mkdir -p "public/miniatures/$size"
  find assets/photos -name '*.jpg' -print0 | xargs -0 -P 4 -I{} \\
    sh -c 'convert "$1" -resize "$2x" -quality 82 "public/miniatures/$2/$(basename "$1")"' _ {} "$size"
done
echo "Miniatures prêtes"
du -sh public/miniatures/*
ls public/miniatures/320 | wc -l
rm -rf .cache/photos`;

const TESTS = `
> studio@1.4.0 test:e2e
> playwright test

Running 24 tests using 4 workers

  ✓  1 tournees.spec.ts:12:3 › affiche les tournées du jour (1.4s)
  ✓  2 tournees.spec.ts:31:3 › regroupe par véhicule (1.1s)
  ✓  3 carte.spec.ts:9:3 › place un point par livraison (2.0s)
  ✘  4 carte.spec.ts:27:3 › suit le véhicule choisi (30.1s)
  ✓  5 retard.spec.ts:8:3 › montre le retard en minutes (0.9s)

  1) carte.spec.ts:27:3 › suit le véhicule choisi

    Test timeout of 30000ms exceeded.

    Error: locator.click: Test timeout of 30000ms exceeded.
    Call log:
      - waiting for getByRole('button', { name: 'Suivre le véhicule' })

      28 |   await page.goto("/tournees");
      29 |   await page.getByText("Véhicule 3").click();
    > 30 |   await page.getByRole("button", { name: "Suivre le véhicule" }).click();
         |                                                                  ^

  1 failed
    carte.spec.ts:27:3 › suit le véhicule choisi
  23 passed (48.2s)
 ELIFECYCLE  Command failed with exit code 1.`;

const serverLine = (i) =>
  `10:${String(12 + Math.floor(i / 6)).padStart(2, "0")}:${String((i * 10) % 60).padStart(2, "0")} [vite] ` +
  ["hmr update /src/tours/TourMap.tsx", "page reload src/tours/plan.ts", "hmr update /src/styles/map.css"][i % 3];

let prepared = false;

/** The two sessions, their agents and their tasks; once for all the scenes. */
async function prepare(view, { world, invoke }) {
  if (!prepared) {
    prepared = true;
    const { studio, notebook } = world.folders;
    const places = placesOf(world, BUSY, studio);
    const calm = placesOf(world, CALM, notebook);
    write(places.transcript, jsonLines(transcript(BUSY, studio, 0, busyTalk(places, studio))));
    write(calm.transcript, jsonLines(transcript(CALM, notebook, 0, calmTalk(calm))));
    writeAgents(places, studio);
    const outputs = {
      bdev00001: `  VITE v8.4.1  ready in 412 ms\n\n  ➜  Local:   http://localhost:5173/\n  ➜  Network: use --host to expose\n\n${Array.from({ length: 260 }, (_, i) => serverLine(i)).join("\n")}\n`,
      btest0001: `${TESTS}\n`,
      bbuild001: "vite v8.4.1 building for production...\n✓ 214 modules transformed.\n✓ built in 3.41s\n",
      bthumbs01: "",
    };
    for (const [id, text] of Object.entries(outputs)) write(join(places.outputs, `${id}.output`), text);
    write(join(calm.outputs, "bexport01.output"), "42 notes écrites dans export/\n");
    // The process that holds the session: this one, as if it had started an hour and a half ago.
    const live = {
      pid: process.pid,
      sessionId: BUSY,
      cwd: studio,
      kind: "interactive",
      entrypoint: "claude-vscode",
      status: "busy",
      startedAt: Date.now() - 90 * MINUTE,
    };
    write(join(world.env.CLAUDE_CONFIG_DIR, "sessions", `${process.pid}.json`), JSON.stringify(live));
    world.talks[BUSY] = [studio, places.transcript];
    world.talks[CALM] = [notebook, calm.transcript];
    for (const id of [CALM, BUSY]) {
      await tell(world, id, "SessionStart", { source: "startup" });
      await tell(world, id, "UserPromptSubmit", { prompt: PROMPTS[id] });
    }
    await tell(world, CALM, "Stop");
  }
  for (let i = 0; i < 100 && !(await invoke("chat_tasks_at_work"))[BUSY]; i++) await view.sleep(100);
}

/** One of Claude Code's hooks, once it is taken. */
const tell = (world, id, name, more = {}) =>
  new Promise((resolve) => {
    const [cwd, transcript_path] = world.talks[id];
    // From the editor, as its extension does.
    const env = { ...world.env, CLAUDE_CODE_ENTRYPOINT: "claude-vscode" };
    const child = spawn(world.hook, [], { env, stdio: ["pipe", "ignore", "inherit"] });
    child.on("exit", resolve);
    child.stdin.end(JSON.stringify({ hook_event_name: name, session_id: id, cwd, transcript_path, ...more }));
  });

/** What the scenes here added to the world, taken back. */
async function cleanUp({ world }) {
  if (!prepared) return;
  prepared = false;
  for (const id of [BUSY, CALM]) {
    await tell(world, id, "SessionEnd");
    const [folder, path] = world.talks[id];
    rmSync(path, { force: true });
    rmSync(path.replace(/\.jsonl$/, ""), { recursive: true, force: true });
    rmSync(placesOf(world, id, folder).outputs, { recursive: true, force: true });
    delete world.talks[id];
  }
  rmSync(join(world.env.CLAUDE_CONFIG_DIR, "sessions", `${process.pid}.json`), { force: true });
}

const at = (minutes, line) => ({ ...line, timestamp: ago(minutes) });

function busyTalk(places, folder) {
  return [
    at(170, user(PROMPTS[BUSY])),
    at(169, says("Je prépare d’abord les miniatures, puis je remplace la carte.")),
    // Before the process that runs now: nothing tells how it ended.
    ...command(places, "bthumbs01", LONG_COMMAND, "Refaire les miniatures des photos", 168),
    ...command(places, "bdocs0001", "pnpm docs:dev --port 4001", "Servir la documentation", 66),
    at(60, uses("t-stop", "TaskStop", { task_id: "bdocs0001" })),
    at(60, result("t-stop", '{"message":"Successfully stopped task: bdocs0001 (pnpm docs:dev)"}')),
    ...command(places, "bbuild001", "pnpm --filter studio build", "Compiler le studio", 52),
    told("bbuild001", 51.8, "completed", 'Background command "Compiler le studio" completed (exit code 0)'),
    at(
      50,
      uses("t-edit", "Edit", {
        file_path: join(folder, "src", "tours", "TourMap.tsx"),
        old_string: 'import { OldMap } from "../map/OldMap";',
        new_string: 'import { MapView } from "../map/MapView";\nimport { useTour } from "./useTour";',
      }),
    ),
    at(50, result("t-edit", "The file has been updated.")),
    told("a5e0c1b2d3f4a5b6", 41, "completed", 'Agent "Écrire les tests du retard" finished'),
    ...command(places, "btest0001", "pnpm --filter studio test:e2e", "Lancer les tests de bout en bout", 33),
    told("btest0001", 32, "failed", 'Background command "Lancer les tests de bout en bout" failed with exit code 1'),
    ...command(places, "bdev00001", "pnpm --filter studio dev", "Servir le studio pendant les essais", 24),
    ...command(places, "bwatch001", "node scripts/check-tiles.mjs --zoom 8..14 --region ouest --retry 5", undefined, 9),
    at(
      8,
      uses("t-mon", "Monitor", {
        command: "tail -F logs/studio.log | grep --line-buffered -i error",
        description: "Erreurs du serveur",
        persistent: true,
      }),
    ),
    at(8, {
      ...result("t-mon", "Monitor started (task mlogs0001)."),
      toolUseResult: { taskId: "mlogs0001", persistent: true },
    }),
    told("mlogs0001", 3, null, 'Monitor event: "Erreurs du serveur"', "error: tile 9/254/179 introuvable"),
    at(
      2,
      says(
        "Deux agents relisent le module des tournées et cherchent les restes de l’ancienne carte ; le studio tourne sur [localhost:5173](http://localhost:5173/) en attendant.",
      ),
    ),
  ];
}

const calmTalk = (places) => [
  at(200, user(PROMPTS[CALM])),
  ...command(places, "bexport01", "node export.mjs --format md", "Exporter les notes", 199),
  told("bexport01", 198, "completed", 'Background command "Exporter les notes" completed (exit code 0)'),
  at(197, says("Les 42 notes sont exportées dans `export/`.")),
];

function writeAgents(places, folder) {
  const file = (name) => join(folder, "src", "tours", name);
  agent(
    places,
    folder,
    "a1f2e3d4c5b6a7f8",
    { agentType: "general-purpose", description: "Relire le module des tournées", answers: "claude-opus-5-5" },
    17,
    0.4,
    [
      user(
        "Relis le module des tournées (`src/tours`) avant le remplacement de la carte.\n\nDis ce qui dépend encore de l’ancienne carte, ce qui casse si un véhicule n’a pas de position, et ce qui manque aux tests. Ne modifie rien.",
      ),
      says("Je commence par le plan des tournées, puis les composants qui s’en servent."),
      uses("r1", "Read", { file_path: file("plan.ts") }),
      result(
        "r1",
        "export function planOf(tour: Tour): Plan {\n  return { stops: tour.stops, vehicle: tour.vehicle };\n}",
      ),
      uses("r2", "Grep", { pattern: "OldMap", path: "src" }),
      result("r2", "src/tours/TourMap.tsx\nsrc/tours/TourPreview.tsx"),
      uses("r3", "Bash", { command: "pnpm --filter studio test src/tours", description: "Lancer les tests du module" }),
      result("r3", "Test Files  3 passed (3)\n     Tests  17 passed (17)"),
      says(
        "Deux composants dépendent encore de l’ancienne carte :\n\n- `TourMap.tsx`, qui lit `vehicle.position` sans vérifier qu’elle existe ;\n- `TourPreview.tsx`, qui recopie ses couleurs.\n\nUn véhicule sans position fait échouer le premier : `planOf` rend la tournée telle quelle.",
      ),
      uses("r4", "Read", { file_path: file("TourPreview.tsx") }),
    ],
    380_400,
  );
  agent(
    places,
    folder,
    "a2b3c4d5e6f7a8b9",
    {
      agentType: "Explore",
      description: "Chercher les restes de l’ancienne carte",
      parentAgentId: "a1f2e3d4c5b6a7f8",
      answers: "claude-haiku-5-5",
    },
    6,
    0.2,
    [
      user("Trouve tout ce qui importe encore `OldMap`, styles et tests compris."),
      uses("e1", "Grep", { pattern: "old-map", path: "src/styles" }),
    ],
    24_800,
  );
  agent(
    places,
    folder,
    "a5e0c1b2d3f4a5b6",
    {
      agentType: "general-purpose",
      description: "Écrire les tests du retard",
      finished: true,
      answers: "claude-sonnet-5-5",
    },
    49,
    41,
    [user("Écris les tests du calcul du retard."), says("Six tests ajoutés dans `delay.test.ts`, tous passent.")],
    61_200,
  );
}

// MARK: What the scenes do

const TOGGLE = ".mi-chat-head-actions [aria-label^='Agents et tâches']";
const shows = (view, text, css = ".mi-chat-links-slot.is-open") =>
  view.until(
    `document.querySelector(${JSON.stringify(css)})?.innerText.includes(${JSON.stringify(text)})`,
    `« ${text} » in ${css}`,
  );
const holds = async (view, expression, what) => {
  if (!(await view.evaluate(`Boolean(${expression})`))) throw new Error(`not so: ${what}`);
};
const pick = (view, css, text) =>
  view.evaluate(
    `[...document.querySelectorAll(${JSON.stringify(css)})].find((e) => e.textContent.includes(${JSON.stringify(text)})).click()`,
  );
async function talk(view, id) {
  await view.until(
    `[...document.querySelectorAll('.mi-chat-row')].some((e) => e.textContent.includes(${JSON.stringify(PROMPTS[id] ?? id)}))`,
    "the conversation",
  );
  await pick(view, ".mi-chat-row", PROMPTS[id] ?? id);
}
/** A click on the row of the list with this title. */
const pickTask = async (view, title) => {
  const row = `[...document.querySelectorAll('[data-task]')].find((e) => e.querySelector('.mi-chat-task-title').textContent.includes(${JSON.stringify(title)}))`;
  await view.until(row, `« ${title} »`);
  await view.evaluate(`${row}.click()`);
};
const openChat = async (view) => {
  await view.press("k", { ctrl: true });
  await view.until("document.querySelector('.mi-chat-list')", "the chat");
};
/** The chat on the busy session, « Agents et tâches » open on its list. */
async function openList(view, bench, id = BUSY) {
  await prepare(view, bench);
  await openChat(view);
  await talk(view, id);
  await view.click(`css=${TOGGLE}`);
  await view.until("document.querySelector('[data-task]')", "the list");
}
async function openTask(view, bench, title) {
  await openList(view, bench);
  await pickTask(view, title);
  await view.until("document.querySelector('.mi-chat-task-body, .mi-chat-task-thread')", "its content");
}
/** Nothing is wider than its place, the panel and the chat's close button end where the chat does. */
const fits = (view) =>
  view.until(
    `[...document.querySelectorAll('.mi-chat-panel, .mi-chat-head, .mi-chat-head-title, .mi-chat-links, .mi-chat-links-list, .mi-chat-task-body, .mi-chat-task-thread .mi-chat-thread')]
      .every((e) => e.scrollWidth <= e.clientWidth + 1) &&
      Math.abs(document.querySelector('.mi-chat-links').getBoundingClientRect().right - document.querySelector('.mi-chat-panel').getBoundingClientRect().right) < 2 &&
      document.querySelector('.mi-chat-close').getBoundingClientRect().right < document.querySelector('.mi-chat-panel').getBoundingClientRect().right`,
    "a panel that fits its place",
  );
const readOnly = (view) =>
  holds(
    view,
    "!document.querySelector('.mi-chat-links-slot').querySelector('textarea, input, .mi-chat-composer, .mi-chat-pinned')",
    "nothing to write in the panel",
  );

// MARK: The scenes

export const SCENES = [
  {
    name: "tasks-list",
    play: async (view, bench) => {
      await openList(view, bench);
      await view.until(`document.querySelector(${JSON.stringify(TOGGLE)}).innerText.includes('5')`, "five at work");
      await holds(
        view,
        `document.querySelector(${JSON.stringify(TOGGLE)}).getAttribute('aria-label') === 'Agents et tâches, 2 agents, 2 commandes, 1 surveillance'`,
        "the button says what is at work",
      );
      for (const text of ["En cours", "Terminés", "Échec · code 1", "Arrêté", "Interrompu", "Lancé par"])
        await shows(view, text);
      await fits(view);
    },
  },
  {
    // The end of the list, its last rows whole.
    name: "tasks-list-end",
    height: 560,
    schemes: ["light"],
    play: async (view, bench) => {
      await openList(view, bench);
      await view.evaluate("document.querySelector('.mi-chat-links-list').scrollTo(0, 9999)");
    },
  },
  {
    // The panel stays open from one conversation to the other; this one never had any.
    name: "tasks-empty",
    play: async (view, bench) => {
      await openList(view, bench);
      await pick(view, ".mi-chat-row", "La recherche doit");
      await shows(view, "Aucun agent ni tâche dans cette conversation.");
      await holds(view, `!document.querySelector(${JSON.stringify(TOGGLE)})`, "no button without a task");
      await fits(view);
    },
  },
  {
    name: "tasks-error",
    schemes: ["light"],
    answers: `{ chat_tasks: () => { throw "Conversation illisible : fichier introuvable"; } }`,
    play: async (view, bench) => {
      await prepare(view, bench);
      await openChat(view);
      await talk(view, BUSY);
      await view.click(`css=${TOGGLE}`);
      await shows(view, "Conversation illisible");
    },
  },
  {
    name: "tasks-agent",
    play: async (view, bench) => {
      await openTask(view, bench, "Relire le module");
      await shows(view, "380\u{a0}k tokens");
      await shows(view, "Claude travaille");
      await readOnly(view);
      await fits(view);
    },
  },
  {
    // Its lines go on: the end stays in view, unless the reader went up.
    name: "tasks-output",
    play: async (view, bench) => {
      await openTask(view, bench, "Servir le studio");
      await shows(view, "Seule la fin de la sortie est affichée.");
      const end = `(() => { const e = document.querySelector('.mi-chat-task-output pre'); return e.scrollHeight - e.clientHeight - e.scrollTop; })()`;
      await holds(view, `${end} < 2`, "the end in view");
      const path = join(placesOf(bench.world, BUSY, bench.world.folders.studio).outputs, "bdev00001.output");
      appendFileSync(path, "10:58:00 [vite] page reload vite.config.ts\n");
      await shows(view, "page reload vite.config.ts");
      await holds(view, `${end} < 2`, "the end still in view");
      await view.evaluate("document.querySelector('.mi-chat-task-output pre').scrollTop = 300");
      await view.sleep(100);
      appendFileSync(path, "10:59:00 [vite] server restarted.\n");
      await shows(view, "server restarted.");
      await holds(
        view,
        "document.querySelector('.mi-chat-task-output pre').scrollTop === 300",
        "the reader left where they are",
      );
      await view.evaluate("document.querySelector('.mi-chat-task-output pre').scrollTop = 99999");
      await fits(view);
    },
  },
  {
    name: "tasks-failed",
    play: async (view, bench) => {
      await openTask(view, bench, "Lancer les tests de bout");
      await shows(view, "ELIFECYCLE");
      await shows(view, "Échec · code 1");
      await fits(view);
    },
  },
  {
    // Folded, then whole; nothing printed.
    name: "tasks-long-command",
    play: async (view, bench) => {
      await openTask(view, bench, "Refaire les miniatures");
      await shows(view, "La commande n’a rien affiché.");
      const height = "document.querySelector('.mi-chat-task-command pre').clientHeight";
      const folded = await view.evaluate(height);
      await view.click("Voir plus");
      await holds(view, `${height} > ${folded}`, "the whole command");
      await view.click("Réduire");
      await holds(view, `${height} === ${folded}`, "folded again");
      await fits(view);
    },
  },
  {
    // The keyboard goes with it: on « Retour à la liste », then on the row left.
    name: "tasks-back",
    height: 560,
    play: async (view, bench) => {
      await openList(view, bench);
      const place = "document.querySelector('.mi-chat-links-list').scrollTop";
      const left = await view.evaluate(`${place} = 9999, ${place}`);
      if (left === 0) throw new Error("the list has nothing to scroll");
      await pickTask(view, "Compiler le studio");
      await shows(view, "214 modules transformed");
      await holds(
        view,
        "document.activeElement.getAttribute('aria-label') === 'Retour à la liste'",
        "the keyboard on the way back",
      );
      await view.click("Retour à la liste");
      await view.until("document.activeElement.dataset.task === 'bbuild001'", "the keyboard on the row");
      await holds(view, `${place} === ${left}`, "the list where it was");
    },
  },
  {
    // Another conversation: its list, and the first one's list when back on it.
    name: "tasks-session",
    play: async (view, bench) => {
      await openTask(view, bench, "Relire le module");
      await talk(view, CALM);
      await shows(view, "Exporter les notes");
      await holds(view, "!document.querySelector('.mi-chat-task-head')", "the list");
      await talk(view, BUSY);
      await view.until("document.querySelectorAll('[data-task]').length > 3", "the first list");
      await holds(view, "!document.querySelector('.mi-chat-task-head')", "still a list");
      await talk(view, CALM);
      await shows(view, "Exporter les notes");
      await fits(view);
    },
  },
  {
    // One content at a time; closed, « Images et liens » is there again, as for « Modifications ».
    name: "tasks-exclusive",
    play: async (view, bench) => {
      const title = "document.querySelector('.mi-chat-links-slot.is-open h2')?.innerText";
      const on = "[...document.querySelectorAll('.mi-chat-links-toggle.is-on')].length";
      await openList(view, bench);
      await holds(view, `${title} === 'Agents et tâches' && ${on} === 1`, "« Agents et tâches » alone");
      await view.click("css=.mi-chat-links-toggle[aria-label^='Modifications']");
      await view.until(`${title} === 'Modifications' && ${on} === 1`, "« Modifications » in its place");
      await view.click(`css=${TOGGLE}`);
      await view.until(`${title} === 'Agents et tâches' && ${on} === 1`, "and back");
      await view.click("css=.mi-chat-links-toggle[aria-label='Images et liens']");
      await view.until(`${title} === 'Images et liens' && ${on} === 1`, "« Images et liens » in its place");
      await view.click(`css=${TOGGLE}`);
      await pickTask(view, "Compiler le studio");
      await view.click("Replier le panneau");
      await view.until(`${title} === 'Images et liens' && ${on} === 1`, "« Images et liens » there again");
      // Folded by the user: nothing comes back behind.
      await view.click("css=.mi-chat-links-toggle[aria-label='Images et liens']");
      await view.click(`css=${TOGGLE}`);
      await view.until("document.querySelector('[data-task]')", "opened again on its list");
      await view.click(`css=${TOGGLE}`);
      await view.until("!document.querySelector('.mi-chat-links-slot.is-open')", "nothing beside the thread");
      await view.click("css=.mi-chat-links-toggle[aria-label='Images et liens']");
      await view.click(`css=${TOGGLE}`);
      // Échap closes the chat, as with the other two.
      await view.press("Escape");
      await view.until("!document.querySelector('.mi-chat-panel')", "the chat closed");
      await openChat(view);
      await view.until(`${title} === 'Images et liens'`, "opened again without it");
    },
  },
  {
    // The smallest window.
    name: "tasks-narrow",
    width: 760,
    height: 620,
    play: async (view, bench) => {
      await openList(view, bench);
      await fits(view);
    },
  },
  {
    // No room for both: over the conversation.
    name: "tasks-narrow-agent",
    width: 760,
    height: 620,
    play: async (view, bench) => {
      await openTask(view, bench, "Relire le module");
      await fits(view);
      await readOnly(view);
    },
  },
  {
    name: "tasks-medium-output",
    width: 1000,
    height: 700,
    play: async (view, bench) => {
      await openTask(view, bench, "Lancer les tests de bout");
      await fits(view);
    },
  },
  {
    name: "tasks-wide-agent",
    width: 2200,
    height: 1200,
    play: async (view, bench) => {
      await openTask(view, bench, "Relire le module");
      await fits(view);
    },
  },
  {
    // Read every 3 s, one at a time, while on screen; an ended one once more, then no longer. What
    // comes late for one left is dropped, and the thread beside is not touched.
    name: "tasks-reads",
    schemes: ["dark"],
    answers: `(${countsReads})()`,
    play: async (view, bench) => {
      const reads = (kind) => view.evaluate(`window.benchReads.${kind}`);
      const equals = async (kind, wanted, what) => {
        const count = await reads(kind);
        if (count !== wanted) throw new Error(`${what}: ${count} reads, not ${wanted}`);
      };
      await prepare(view, bench);
      await openChat(view);
      await talk(view, CALM);
      // Once, for the button.
      await view.until(`document.querySelector(${JSON.stringify(TOGGLE)})`, "the button");
      await view.sleep(3400);
      await equals("list", 1, "the panel closed");
      await view.click(`css=${TOGGLE}`);
      await view.until("document.querySelector('[data-task]')", "the list");
      await view.evaluate(
        "window.benchTouched = 0; new MutationObserver(() => window.benchTouched++).observe(document.querySelector('.mi-chat-thread'), { subtree: true, childList: true, characterData: true, attributes: true })",
      );
      await view.sleep(3600);
      await equals("list", 3, "the list on screen");
      await holds(view, "window.benchTouched === 0", "the thread beside, untouched");
      // Not while the page is hidden; at once when it is seen again.
      const hide = (hidden) =>
        view.evaluate(
          `Object.defineProperty(document, 'hidden', { configurable: true, get: () => ${hidden} }); document.dispatchEvent(new Event('visibilitychange'))`,
        );
      await hide(true);
      await view.sleep(3600);
      await equals("list", 3, "the page hidden");
      await hide(false);
      await view.sleep(400);
      await equals("list", 4, "the page seen again");
      // At work for two reads, ended at the third: a fourth, the last.
      await pickTask(view, "Tâche en cours");
      await view.sleep(400);
      await equals("ending", 1, "one opened");
      await shows(view, "lecture 1");
      await view.sleep(12_800);
      await equals("ending", 4, "one that ended");
      await equals("list", 4, "the list, behind it");
      // One that ended before is read once; the slow one left before its answer is not shown.
      await view.click("Retour à la liste");
      await pickTask(view, "Tâche lente");
      await view.sleep(300);
      await view.click("Retour à la liste");
      await pickTask(view, "Tâche finie");
      await shows(view, "sortie de la tâche finie", ".mi-chat-task-output");
      await view.sleep(3600);
      await equals("ended", 1, "one ended before");
      await holds(view, "!document.querySelector('.mi-chat-links-slot').innerText.includes('lente')", "what came late");
      await equals("most", 1, "at a time");
    },
    clean: cleanUp,
  },
];

/** Runs in the page: answers for three tasks, and counts what is asked of them. */
function countsReads() {
  const reads = { list: 0, ending: 0, ended: 0, slow: 0, now: 0, most: 0 };
  window.benchReads = reads;
  const answer = async (kind, wait, value) => {
    reads[kind] += 1;
    reads.now += 1;
    reads.most = Math.max(reads.most, reads.now);
    await new Promise((done) => setTimeout(done, wait));
    reads.now -= 1;
    return value(reads[kind]);
  };
  const task = (id, title, atWork) => ({
    id,
    kind: "command",
    title,
    detail: `pnpm ${id}`,
    state: atWork ? "atWork" : "done",
    stateLabel: atWork ? "En cours" : "Terminé",
    startedAt: 1,
    endedAt: atWork ? null : 2,
    timeLabel: atWork ? "En cours depuis 4 min" : "Terminé il y a 2 min, en 4 min",
    durationLabel: "4 min",
    tokens: null,
    tokensLabel: null,
    activity: null,
    parentId: null,
    parentLabel: null,
  });
  const content = (of, output) => ({ task: of, command: of.detail, messages: [], output, outputNote: null });
  return {
    chat_tasks: () =>
      answer("list", 50, () => ({
        items: [
          task("ending", "Tâche en cours", true),
          task("slow", "Tâche lente", true),
          task("ended", "Tâche finie"),
        ],
        atWork: { agents: 0, commands: 2, monitors: 0, others: 0, total: 2, label: "2 commandes" },
        olderLabel: "45 plus anciens",
      })),
    chat_task_content: ({ taskId }) =>
      taskId === "ending"
        ? answer("ending", 50, (n) => content(task("ending", "Tâche en cours", n < 3), `lecture ${n}`))
        : taskId === "slow"
          ? answer("slow", 1500, () => content(task("slow", "Tâche lente", true), "sortie de la tâche lente"))
          : answer("ended", 50, () => content(task("ended", "Tâche finie"), "sortie de la tâche finie")),
  };
}
