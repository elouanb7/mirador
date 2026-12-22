// The bench's `claude`: tells Mirador's hook what Claude Code would, writes the conversation, and
// answers each message with a sentence (« Prends ton temps »: it works ten seconds). It reads no model
// and no network.
import { spawnSync } from "node:child_process";
import { appendFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";

const [hook, ...args] = process.argv.slice(2);
const after = (name) => (args.includes(name) ? args[args.indexOf(name) + 1] : undefined);
const id = after("--session-id") ?? after("--resume");
if (!id) process.exit(1);
const first = args.includes("--") ? args[args.indexOf("--") + 1] : null;
const cwd = process.cwd();
const folder = join(process.env.CLAUDE_CONFIG_DIR, "projects", cwd.replace(/[^A-Za-z0-9]/g, "-"));
const transcript = join(folder, `${id}.jsonl`);
mkdirSync(folder, { recursive: true });

let parentUuid = null;
const write = (type, message) => {
  const uuid = crypto.randomUUID();
  const line = { parentUuid, uuid, sessionId: id, cwd, type, timestamp: new Date().toISOString(), message };
  appendFileSync(transcript, `${JSON.stringify(line)}\n`);
  parentUuid = uuid;
};
const tell = (hook_event_name, more = {}) => {
  const event = {
    hook_event_name,
    session_id: id,
    cwd,
    transcript_path: transcript,
    permission_mode: after("--permission-mode") ?? "default",
    ...more,
  };
  spawnSync(hook, [], { input: JSON.stringify(event) });
};
const take = (prompt) => {
  write("user", { role: "user", content: prompt });
  tell("UserPromptSubmit", { prompt });
  process.stdout.write(`\r\n> ${prompt}\r\n`);
  setTimeout(
    () => {
      write("assistant", {
        id: `msg_${crypto.randomUUID()}`,
        type: "message",
        role: "assistant",
        model: "claude-opus-5-5",
        stop_reason: "end_turn",
        content: [{ type: "text", text: `Bien reçu : « ${prompt.slice(0, 80)} ». C’est fait.` }],
        usage: { input_tokens: 500, output_tokens: 40, cache_read_input_tokens: 0, cache_creation_input_tokens: 0 },
      });
      tell("Stop");
      process.stdout.write("\r\n> ");
    },
    prompt.includes("Prends ton temps") ? 10_000 : 700,
  );
};

tell("SessionStart", { source: args.includes("--resume") ? "resume" : "startup" });
// As Claude Code does: a message of several lines arrives as one paste.
process.stdout.write("\u001b[?2004h");
if (first) take(first);
process.stdin.setRawMode?.(true);
let typed = "";
process.stdin.on("data", (bytes) => {
  typed += bytes.toString("utf8");
  if (typed.includes("\u0003") || typed.includes("\u0004")) process.exit(0);
  const end = typed.lastIndexOf("\r");
  if (end < 0) return;
  const message = typed
    .slice(0, end)
    .replaceAll("\u001b[200~", "")
    .replaceAll("\u001b[201~", "")
    .replaceAll("\u001b", "")
    .trim();
  typed = "";
  if (message) take(message);
});
process.on("SIGHUP", () => {
  tell("SessionEnd");
  process.exit(0);
});
