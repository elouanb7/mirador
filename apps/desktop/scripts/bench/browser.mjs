// A Chrome without a window, driven through its debugging protocol: enough to open the bench's
// page, click, type and take a picture. No dependency: Node's own WebSocket.
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const CHROMES = [
  process.env.CHROME,
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  "/usr/bin/google-chrome",
  "/usr/bin/chromium",
  "/usr/bin/chromium-browser",
  "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
];
export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export async function openBrowser(profile) {
  const program = CHROMES.find((path) => path && existsSync(path));
  if (!program) throw new Error("Chrome is missing: give its path in CHROME");
  mkdirSync(profile, { recursive: true });
  const chrome = spawn(
    program,
    [
      "--headless=new",
      "--remote-debugging-port=0",
      `--user-data-dir=${profile}`,
      "--no-first-run",
      "--hide-scrollbars",
      "about:blank",
    ],
    { stdio: "ignore" },
  );
  const portFile = join(profile, "DevToolsActivePort");
  for (let i = 0; i < 100 && !existsSync(portFile); i++) await sleep(100);
  const [port, path] = readFileSync(portFile, "utf8").split("\n");
  const socket = new WebSocket(`ws://127.0.0.1:${port}${path}`);
  await new Promise((resolve, reject) => {
    socket.onopen = resolve;
    socket.onerror = reject;
  });
  let last = 0;
  const waiting = new Map();
  const listeners = new Set();
  socket.onmessage = ({ data }) => {
    const message = JSON.parse(data);
    if (message.id) {
      const { resolve, reject } = waiting.get(message.id);
      waiting.delete(message.id);
      if (message.error) reject(new Error(message.error.message));
      else resolve(message.result);
    } else for (const listener of listeners) listener(message);
  };
  const call = (method, params = {}, sessionId) =>
    new Promise((resolve, reject) => {
      last += 1;
      waiting.set(last, { resolve, reject });
      socket.send(JSON.stringify({ id: last, method, params, sessionId }));
    });
  return {
    page: (options) => openPage(call, listeners, options),
    close: () => {
      socket.close();
      chrome.kill();
    },
  };
}

async function openPage(call, listeners, { url, width = 1180, height = 780, scale = 2, before = "" }) {
  const { targetId } = await call("Target.createTarget", { url: "about:blank" });
  const { sessionId } = await call("Target.attachToTarget", { targetId, flatten: true });
  const send = (method, params) => call(method, params, sessionId);
  const errors = [];
  listeners.add((message) => {
    if (message.sessionId !== sessionId) return;
    if (message.method === "Runtime.exceptionThrown") {
      const { exceptionDetails } = message.params;
      errors.push(exceptionDetails.exception?.description ?? exceptionDetails.text);
    }
    if (message.method === "Runtime.consoleAPICalled" && message.params.type === "error")
      errors.push(message.params.args.map((a) => a.value ?? a.description).join(" "));
  });
  await send("Runtime.enable");
  await send("Page.enable");
  await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: scale, mobile: false });
  if (before) await send("Page.addScriptToEvaluateOnNewDocument", { source: before });
  await send("Page.navigate", { url });

  const evaluate = async (expression) => {
    const { result, exceptionDetails } = await send("Runtime.evaluate", {
      expression,
      awaitPromise: true,
      returnByValue: true,
    });
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    return result.value;
  };
  /** Waits until `expression` (JavaScript) is true in the page. */
  const until = async (expression, what = expression, ms = 8000) => {
    const end = Date.now() + ms;
    while (Date.now() < end) {
      if (await evaluate(`Boolean(${expression})`)) return;
      await sleep(40);
    }
    throw new Error(`never came: ${what}\n${errors.join("\n")}`);
  };
  /** The centre of the last shown element with this text (or this aria-label, or `css=…`). */
  const FIND = `(wanted) => {
    const css = wanted.startsWith("css=");
    const all = css
      ? [...document.querySelectorAll(wanted.slice(4))]
      : [...document.querySelectorAll("button, a, [role], label, input, textarea, h1, h2, h3, span, div")].filter(
          (e) => e.getAttribute("aria-label") === wanted || (e.innerText ?? "").trim() === wanted,
        );
    const shown = all.filter((e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0; });
    const found = css ? shown[0] : (shown.filter((e) => e.closest("button, a, [role]")).at(-1) ?? shown.at(-1));
    if (!found) return null;
    found.scrollIntoView({ block: "nearest" });
    const r = found.getBoundingClientRect();
    return { x: r.x + r.width / 2, y: r.y + r.height / 2 };
  }`;
  const at = async (wanted) => {
    const call = `(${FIND})(${JSON.stringify(wanted)})`;
    await until(call, `« ${wanted} »`);
    return evaluate(call);
  };
  const mouse = (type, { x, y }, more = {}) => send("Input.dispatchMouseEvent", { type, x, y, ...more });
  /** Where it is once it no longer moves: a list folds, a row goes, and the click would land beside. */
  const settled = async (wanted) => {
    let place = await at(wanted);
    for (let i = 0; i < 40; i++) {
      await sleep(40);
      const now = await at(wanted);
      if (now.x === place.x && now.y === place.y) break;
      place = now;
    }
    return place;
  };
  const click = async (wanted, more = {}) => {
    const place = await settled(wanted);
    await mouse("mouseMoved", place);
    await mouse("mousePressed", place, { button: "left", clickCount: 1, ...more });
    await mouse("mouseReleased", place, { button: "left", clickCount: 1, ...more });
    await sleep(60);
  };
  const KEYS = {
    Enter: 13,
    Escape: 27,
    Tab: 9,
    ArrowDown: 40,
    ArrowUp: 38,
    ArrowLeft: 37,
    ArrowRight: 39,
    Backspace: 8,
  };
  return {
    evaluate,
    until,
    errors,
    sleep,
    at,
    click,
    rightClick: async (wanted) => {
      const place = await at(wanted);
      await mouse("mousePressed", place, { button: "right", clickCount: 1 });
      await mouse("mouseReleased", place, { button: "right", clickCount: 1 });
      await sleep(60);
    },
    hover: async (wanted) => {
      await mouse("mouseMoved", await at(wanted));
      await sleep(60);
    },
    /** From one element to another, the button held. */
    drag: async (from, to) => {
      const start = await at(from);
      const end = await at(to);
      await mouse("mousePressed", start, { button: "left", clickCount: 1 });
      for (let i = 1; i <= 8; i++) {
        const place = { x: start.x + ((end.x - start.x) * i) / 8, y: start.y + ((end.y - start.y) * i) / 8 };
        await mouse("mouseMoved", place, { button: "left", buttons: 1 });
        await sleep(15);
      }
      return { drop: () => mouse("mouseReleased", end, { button: "left", clickCount: 1 }) };
    },
    type: async (text) => {
      await send("Input.insertText", { text });
      await sleep(60);
    },
    /** `press("Enter")`, `press("k", { ctrl: true })`. */
    press: async (key, { ctrl = false, alt = false, shift = false } = {}) => {
      const modifiers = (alt ? 1 : 0) + (ctrl ? 2 : 0) + (shift ? 8 : 0);
      const code = KEYS[key] ? key : `Key${key.toUpperCase()}`;
      const windowsVirtualKeyCode = KEYS[key] ?? key.toUpperCase().charCodeAt(0);
      const text = key === "Enter" ? "\r" : key.length === 1 && !ctrl && !alt ? key : undefined;
      await send("Input.dispatchKeyEvent", { type: "keyDown", key, code, modifiers, windowsVirtualKeyCode, text });
      await send("Input.dispatchKeyEvent", { type: "keyUp", key, code, modifiers, windowsVirtualKeyCode });
      await sleep(60);
    },
    shot: async (path) => {
      const { data } = await send("Page.captureScreenshot", { format: "png" });
      writeFileSync(path, Buffer.from(data, "base64"));
    },
    close: () => call("Target.closeTarget", { targetId }),
  };
}
