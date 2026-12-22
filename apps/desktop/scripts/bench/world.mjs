// The bench's invented data: a home folder with an editor, three projects under git, their
// conversations and STATUS.md, and a `claude` that only pretends. Nothing of the user's is read:
// the core gets this folder as its home (`env`).
import { execFileSync, spawn } from "node:child_process";
import { chmodSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));

const MINUTE = 60_000;
export const SESSIONS = {
  /** Waits for a permission. */
  tours: "11111111-0000-4000-8000-000000000001",
  /** Done, to review: it changed files. */
  search: "11111111-0000-4000-8000-000000000002",
  /** Works. */
  studio: "11111111-0000-4000-8000-000000000003",
  /** At rest since yesterday. */
  notebook: "11111111-0000-4000-8000-000000000004",
};

/** Builds the world under `root` (emptied first), the sockets under `short` (their path has 104
 *  bytes on macOS), and returns what the processes need. */
export function buildWorld(root, short, hook) {
  rmSync(root, { recursive: true, force: true });
  const home = join(root, "home");
  const claude = join(root, "claude");
  const code = join(home, "Code");
  const env = {
    PATH: `${join(root, "bin")}:${process.env.PATH}`,
    HOME: home,
    USER: "camille",
    SHELL: "/bin/zsh",
    LANG: "fr_FR.UTF-8",
    TERM: "xterm-256color",
    MIRADOR_LANGUAGE: "fr",
    MIRADOR_DATA_DIR: join(root, "data"),
    MIRADOR_SOCKET: join(short, "s.sock"),
    MIRADOR_COPIES_DIR: join(root, "copies"),
    MIRADOR_KEPT_DIR: join(short, "kept"),
    CLAUDE_CONFIG_DIR: claude,
    GIT_CONFIG_GLOBAL: join(home, ".gitconfig"),
    GIT_CONFIG_NOSYSTEM: "1",
  };
  const write = (path, text) => {
    mkdirSync(dirname(path), { recursive: true });
    writeFileSync(path, text);
  };
  const git = (folder, ...args) => execFileSync("git", args, { cwd: folder, env, stdio: "pipe" });

  mkdirSync(join(root, "data"), { recursive: true });
  write(
    join(home, ".gitconfig"),
    "[user]\n\tname = Camille\n\temail = camille@example.com\n[init]\n\tdefaultBranch = main\n",
  );
  // The login shell finds the pretended `claude` first.
  write(join(home, ".zprofile"), `export PATH="${join(root, "bin")}:$PATH"\n`);
  write(join(home, ".zshrc"), "PROMPT='%1~ %# '\n");
  write(
    join(root, "bin", "claude"),
    `#!/bin/sh\nexec "${process.execPath}" "${join(here, "claude.mjs")}" "${hook}" "$@"\n`,
  );
  chmodSync(join(root, "bin", "claude"), 0o755);
  // GitHub is never asked: this `gh` is found before the real one, and is signed out.
  write(join(root, "bin", "gh"), "#!/bin/sh\nexit 1\n");
  chmodSync(join(root, "bin", "gh"), 0o755);

  // The projects.
  const portal = join(code, "atelier", "portail");
  const studio = join(code, "atelier", "studio");
  const notebook = join(code, "perso", "carnet");
  for (const [folder, name] of [
    [portal, "portail"],
    [studio, "studio"],
    [notebook, "carnet"],
  ]) {
    write(
      join(folder, "package.json"),
      `{\n  "name": "${name}",\n  "scripts": { "dev": "vite", "test": "vitest" }\n}\n`,
    );
    write(join(folder, "README.md"), `# ${name}\n`);
  }
  write(join(portal, "pnpm-lock.yaml"), "lockfileVersion: '9.0'\n");
  write(join(portal, ".gitignore"), ".env*\nnode_modules\n");
  write(join(portal, ".env"), "PORT=3000\n");
  write(join(portal, "src", "search.ts"), OLD_SEARCH);
  write(
    join(portal, "STATUS.md"),
    `# État du projet

## En cours : tournées du matin
- [x] Lire les tournées du jour
- [x] Regrouper par véhicule
- [ ] Afficher le retard sur la carte
- [ ] Prévenir le client

## Fait récemment
- Recherche des clients sans accents ni majuscules.

## À valider
- La recherche : taper « helene » et retrouver « Hélène ».
- Le bandeau de retard sur téléphone.

## Prochaine étape
- Export des tournées en PDF.

## Bloquants
- Clé de test du service de cartes.
`,
  );
  for (const folder of [portal, studio, notebook]) {
    git(folder, "init", "-q");
    git(folder, "add", "-A");
    git(folder, "commit", "-qm", "Premier état");
  }

  // The editor: installed, with the extension, and it knows the three projects.
  const config = process.platform === "darwin" ? join(home, "Library", "Application Support") : join(home, ".config");
  mkdirSync(join(home, ".cursor", "extensions", "anthropic.claude-code-2.1.0"), { recursive: true });
  [portal, studio, notebook].forEach((folder, i) =>
    write(
      join(config, "Cursor", "User", "workspaceStorage", `w${i}`, "workspace.json"),
      JSON.stringify({ folder: `file://${folder}` }),
    ),
  );

  // The conversations.
  const now = Date.now();
  const talk = (id, folder, startedAgo, lines) => {
    const path = join(claude, "projects", folder.replace(/[^A-Za-z0-9]/g, "-"), `${id}.jsonl`);
    const texts = transcript(id, folder, now - startedAgo, lines);
    write(path, texts.map((line) => JSON.stringify(line)).join("\n") + "\n");
    return path;
  };
  const talks = {
    [SESSIONS.tours]: [portal, talk(SESSIONS.tours, portal, 38 * MINUTE, TOURS)],
    [SESSIONS.search]: [portal, talk(SESSIONS.search, portal, 95 * MINUTE, SEARCH(portal))],
    [SESSIONS.studio]: [studio, talk(SESSIONS.studio, studio, 12 * MINUTE, STUDIO)],
    [SESSIONS.notebook]: [notebook, talk(SESSIONS.notebook, notebook, 26 * 60 * MINUTE, NOTEBOOK)],
  };
  write(join(portal, "src", "search.ts"), NEW_SEARCH);

  return { root, env, hook, talks, folders: { portal, studio, notebook } };
}

/** Claude Code's hooks, in the order that leaves each session in its state. Returns the process
 *  that waits for the permission: it ends with its answer. */
export async function tellHooks(world) {
  const send = (id, name, more = {}) => {
    const [cwd, transcript_path] = world.talks[id];
    const child = spawn(world.hook, [], { env: world.env, stdio: ["pipe", "ignore", "inherit"] });
    child.stdin.end(JSON.stringify({ hook_event_name: name, session_id: id, cwd, transcript_path, ...more }));
    return child;
  };
  const sent = (...args) => new Promise((resolve) => send(...args).on("exit", resolve));
  for (const [id, prompt] of [
    [SESSIONS.notebook, "Range les notes de réunion par client."],
    [SESSIONS.search, "La recherche doit ignorer les accents."],
    [SESSIONS.studio, "Ajoute un thème sombre au studio."],
    [SESSIONS.tours, "Affiche le retard des tournées sur la carte."],
  ]) {
    await sent(id, "SessionStart", { source: "startup" });
    await sent(id, "UserPromptSubmit", { prompt });
  }
  await sent(SESSIONS.notebook, "Stop", {});
  await sent(SESSIONS.notebook, "SessionEnd", {});
  await sent(SESSIONS.search, "Stop", {});
  return send(SESSIONS.tours, "PermissionRequest", {
    tool_name: "Bash",
    tool_input: { command: "pnpm add leaflet", description: "Ajouter la carte" },
  });
}

const OLD_SEARCH = `import type { Client } from "./clients";

export function search(clients: Client[], text: string): Client[] {
  const wanted = text.trim();
  return clients.filter((client) => client.name.includes(wanted));
}
`;
const NEW_SEARCH = `import type { Client } from "./clients";

/** Without accents nor capitals: « helene » finds « Hélène ». */
function plain(text: string): string {
  return text.normalize("NFD").replace(/\\p{Diacritic}/gu, "").toLowerCase();
}

export function search(clients: Client[], text: string): Client[] {
  const wanted = plain(text.trim());
  if (!wanted) return clients;
  return clients.filter((client) => plain(client.name).includes(wanted));
}
`;

/** A conversation's lines as Claude Code writes them, a minute apart. */
export function transcript(sessionId, cwd, start, lines) {
  let parentUuid = null;
  return lines.map((line, i) => {
    const uuid = `${sessionId.slice(0, 24)}${String(i).padStart(12, "0")}`;
    const entry = {
      parentUuid,
      uuid,
      sessionId,
      cwd,
      isSidechain: false,
      userType: "external",
      timestamp: new Date(start + i * MINUTE).toISOString(),
      ...line,
    };
    if (entry.type === "assistant") {
      entry.message = {
        id: `msg_${uuid}`,
        type: "message",
        role: "assistant",
        model: "claude-opus-5-5",
        usage: {
          input_tokens: 900,
          output_tokens: 1400,
          cache_read_input_tokens: 61_000,
          cache_creation_input_tokens: 4_200,
        },
        ...line.message,
      };
    }
    parentUuid = uuid;
    return entry;
  });
}

export const user = (content) => ({ type: "user", message: { role: "user", content } });
export const says = (text) => ({
  type: "assistant",
  message: { content: [{ type: "text", text }], stop_reason: "end_turn" },
});
export const uses = (id, name, input) => ({
  type: "assistant",
  message: { content: [{ type: "tool_use", id, name, input }], stop_reason: "tool_use" },
});
export const result = (id, content, more = {}) => ({
  ...user([{ type: "tool_result", tool_use_id: id, content }]),
  ...more,
});

const TOURS = [
  user("Affiche le retard des tournées sur la carte."),
  says("Je regarde comment les tournées arrivent, puis j’ajoute la carte."),
  uses("t1", "Read", { file_path: "src/tours.ts" }),
  result("t1", "export const tours = [];"),
  uses("t2", "Bash", { command: "pnpm add leaflet", description: "Ajouter la carte" }),
];
const SEARCH = (folder) => [
  user("La recherche doit ignorer les accents."),
  uses("s1", "Edit", {
    file_path: join(folder, "src", "search.ts"),
    old_string: "  const wanted = text.trim();\n  return clients.filter((client) => client.name.includes(wanted));",
    new_string:
      "  const wanted = plain(text.trim());\n  if (!wanted) return clients;\n  return clients.filter((client) => plain(client.name).includes(wanted));",
  }),
  result("s1", "The file has been updated."),
  uses("s2", "Bash", { command: "pnpm test", description: "Lancer les tests" }),
  result("s2", "Test Files  4 passed (4)\n     Tests  31 passed (31)"),
  says(
    "La recherche ignore maintenant les accents et les majuscules : « helene » trouve « Hélène ». Les 31 tests passent.\n\n**Fait** : recherche sans accents.\n**À valider** : essayer « helene » dans la liste des clients.\n**Suite** : la même règle pour les adresses.",
  ),
];
const STUDIO = [
  user("Ajoute un thème sombre au studio."),
  says("Je commence par les couleurs, puis chaque écran."),
  uses("u1", "Bash", { command: "rg -l '#fff' src", description: "Trouver les couleurs écrites en dur" }),
];
const NOTEBOOK = [
  user("Range les notes de réunion par client."),
  says("Les 42 notes sont rangées dans un dossier par client."),
];
