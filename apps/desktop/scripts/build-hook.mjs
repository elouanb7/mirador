// Builds `mirador-hook` from the root workspace and copies it where Tauri expects a sidecar
// (`src-tauri/binaries/mirador-hook-<target triple>[.exe]`). Run before `tauri dev`/`tauri build`.
//
//     node scripts/build-hook.mjs [--release] [--target <triple>]
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, chmodSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, "..", "..", "..");
const args = process.argv.slice(2);
const release = args.includes("--release");
const targetIndex = args.indexOf("--target");
const target =
  targetIndex >= 0
    ? args[targetIndex + 1]
    : execFileSync("rustc", ["--print", "host-tuple"], { encoding: "utf8" }).trim();

const cargoArgs = ["build", "-p", "mirador-hook"];
if (release) cargoArgs.push("--release");
if (targetIndex >= 0) cargoArgs.push("--target", target);
execFileSync("cargo", cargoArgs, { cwd: repo, stdio: "inherit" });

const exe = target.includes("windows") ? ".exe" : "";
const profile = release ? "release" : "debug";
const built =
  targetIndex >= 0
    ? join(repo, "target", target, profile, `mirador-hook${exe}`)
    : join(repo, "target", profile, `mirador-hook${exe}`);
const binaries = join(here, "..", "src-tauri", "binaries");
mkdirSync(binaries, { recursive: true });
const sidecar = join(binaries, `mirador-hook-${target}${exe}`);
copyFileSync(built, sidecar);
if (!exe) chmodSync(sidecar, 0o755);
console.log(`mirador-hook -> ${sidecar}`);
