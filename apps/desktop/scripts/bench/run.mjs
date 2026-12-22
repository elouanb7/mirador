// Draws and checks the interface's screens without the app: the real core on invented data
// (world.mjs), the interface in a Chrome without a window, one picture a scene and a theme.
//
//   npm run bench -- <folder for the pictures> [part of a scene's name…]
//
// It opens no window of Mirador, reads nothing of the user's, and stops what it started.
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { createServer } from "node:net";
import { homedir, tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { openBrowser, sleep } from "./browser.mjs";
import { SCENES } from "./scenes.mjs";
import { buildWorld, tellHooks } from "./world.mjs";

const app = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const root = resolve(app, "../..");
const [target, ...wanted] = process.argv.slice(2);
if (!target) {
  console.error("usage: npm run bench -- <folder> [part of a scene's name…]");
  process.exit(2);
}
const out = resolve(target);
mkdirSync(out, { recursive: true });
const scenes = SCENES.filter((s) => !wanted.length || wanted.some((w) => s.name.includes(w)));

execFileSync("cargo", ["build", "-q", "--features", "bench", "--example", "bench"], {
  cwd: join(app, "src-tauri"),
  stdio: "inherit",
});
execFileSync("cargo", ["build", "-q", "-p", "mirador-hook"], { cwd: root, stdio: "inherit" });
const targets = process.env.CARGO_TARGET_DIR;
const hook = join(targets ?? join(root, "target"), "debug", "mirador-hook");
const server = join(targets ?? join(app, "src-tauri", "target"), "debug", "examples", "bench");

const freePort = () =>
  new Promise((done) => {
    const probe = createServer().listen(0, "127.0.0.1", () => {
      const { port } = probe.address();
      probe.close(() => done(port));
    });
  });

// The sockets in a short path; the projects out of the temporary folders (the core looks for none
// there) and out of this repository (they would count as its folders).
const short = mkdtempSync(join(existsSync("/private/tmp") ? "/private/tmp" : tmpdir(), "mb-"));
const cache = join(homedir(), ".cache", "mirador-bench");
mkdirSync(cache, { recursive: true });
const work = mkdtempSync(join(cache, "run-"));
const started = [];
const start = (program, args, options) => {
  const child = spawn(program, args, { stdio: ["ignore", "pipe", "inherit"], ...options });
  started.push(child);
  return child;
};
const says = (child, word) =>
  new Promise((done, fail) => {
    child.stdout.on("data", (text) => String(text).includes(word) && done());
    child.on("exit", (code) => fail(new Error(`${child.spawnfile} ended (${code})`)));
  });

let failed = 0;
let browser;
try {
  const [corePort, pagePort] = [await freePort(), await freePort()];
  const world = buildWorld(join(work, "w"), short, hook);
  const ports = { MIRADOR_BENCH_PORT: String(corePort), MIRADOR_BENCH_PAGE: String(pagePort) };
  const core = start(server, [], { env: { ...world.env, ...ports } });
  // Its own cache (Vite allows one server a cache), so several runs can go side by side.
  const page = start(process.execPath, [join(app, "node_modules/vite/bin/vite.js")], {
    cwd: app,
    env: { ...process.env, ...ports, MIRADOR_BENCH_CACHE: join(work, "vite") },
  });
  await Promise.all([says(core, "ready"), says(page, String(pagePort))]);

  const headers = { "x-mirador-bench": "1", "content-type": "application/json" };
  const invoke = async (command, args = {}) => {
    const url = `http://127.0.0.1:${corePort}/invoke/${command}`;
    const response = await fetch(url, { method: "POST", headers, body: JSON.stringify(args) });
    const value = await response.json();
    if (!response.ok) throw new Error(`${command}: ${JSON.stringify(value)}`);
    return value;
  };
  await invoke("detect_workspaces");
  let state = await invoke("get_state");
  for (let i = 0; i < 100 && state.workspaces.length < 3; i++) {
    await sleep(100);
    state = await invoke("get_state");
  }
  for (const workspace of state.workspaces) await invoke("validate_workspace", { id: workspace.id });
  await invoke("update_settings", { settings: { ...state.settings, setupDone: true, usageFromClaudeCode: false } });
  started.push(await tellHooks(world));

  browser = await openBrowser(join(work, "chrome"));
  for (const scene of scenes) {
    for (const scheme of scene.schemes ?? ["dark", "light"]) {
      const query = new URLSearchParams({ scheme, ...scene.query });
      const view = await browser.page({
        url: `http://127.0.0.1:${pagePort}/bench.html?${query}`,
        width: scene.width,
        height: scene.height,
        before: scene.answers ? `window.benchAnswers = ${scene.answers};` : "",
      });
      const name = `${scene.name}-${scheme}`;
      try {
        await view.until("document.querySelector('.mi-root, .mi-float')", "the interface");
        await scene.play?.(view, { invoke, world, scheme });
        await sleep(scene.settle ?? 350);
        if (view.errors.length) throw new Error(view.errors.join("\n"));
        console.log(`ok   ${name}`);
      } catch (error) {
        failed += 1;
        console.log(`FAIL ${name}\n     ${error.message.replaceAll("\n", "\n     ")}`);
      }
      await view.shot(join(out, `${name}.png`));
      await view.close();
      // What the scene leaves in the world, once drawn.
      await scene.clean?.({ invoke, world });
    }
  }
} catch (error) {
  failed += 1;
  console.error(error);
} finally {
  browser?.close();
  for (const child of started) child.kill();
  await sleep(300);
  for (const folder of [work, short]) rmSync(folder, { recursive: true, force: true });
}
process.exit(failed ? 1 : 0);
