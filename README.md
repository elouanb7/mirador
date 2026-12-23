<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/charte/logos/mirador-objectif-reverse.svg">
  <img src="docs/charte/logos/mirador-objectif.svg" width="88" alt="Mirador logo">
</picture>

# Mirador

**The control tower for your Claude Code sessions.**

Answer permissions and questions from your Mac's notch, without hunting for the window that asked.

[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
![macOS 26+](https://img.shields.io/badge/macOS-26%2B-black)
![Windows and Linux: experimental](https://img.shields.io/badge/Windows%20%7C%20Linux-experimental-orange)
![Built with Rust and SwiftUI](https://img.shields.io/badge/built%20with-Rust%20%2B%20SwiftUI-f05a28)

[Features](#features) · [Compatibility](#compatibility) · [Install](#install) · [Privacy](#privacy-and-safety) · [FAQ](#faq) · [Development](#development)

<img src="docs/images/notch-dark.webp" width="620" alt="The open notch: a permission with Allow, Always and Deny, a question with its choices, and a notification">

</div>

You have five Claude Code sessions running across four projects. One has been waiting for a `y` for ten minutes, and you don't know which.

Mirador watches every Claude Code session on your machine. When one needs you, the notch lights up with a soft sound. Hover over it, answer, and go back to what you were doing. The rest of the time, Mirador stays out of the way and keeps your sessions sorted by project.

> [!NOTE]
> Mirador is young and moving fast. macOS is the main platform: the app is signed and checked by Apple. The Windows package is not signed yet, so Windows asks you to confirm before the first launch ([how](#windows-and-linux)).

## Features

**Answer without switching windows.** Allow, always allow or deny a command. Pick an answer to Claude's question, or type your own. If you would rather reply in the editor, its own prompt stays open too.

**See everything at a glance.** What is waiting, what is running, what is ready to review and what is idle, grouped by workspace. Workspaces are detected from the folders you open in your editor. Pin them, hide them or tag them.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/overview-dark.webp">
  <img src="docs/images/overview-light.webp" alt="The Overview page: two requests waiting, then the list of sessions with their state, tokens and API cost">
</picture>

**Start work in the right project.** Press <kbd>⌘K</kbd> (or <kbd>⌃⌥Space</kbd> from any app), describe the task, and Mirador suggests the workspace. Press Enter and Claude Code starts there, inside Mirador, with your request as its first message. It keeps running when you quit Mirador or it updates, and comes back when Mirador opens; <kbd>⌥⌘Q</kbd> quits and stops these sessions. On Linux, that is in the tray menu; on Windows, quitting stops them, and Mirador asks first if one is working. The Launch button's menu lets you pick an editor instead: any of the editors checked in Settings that can take the request, shown with its icon. It opens in the project with the prompt filled in. Attach files and images before you pick the project, if you like.

**Review what an agent did.** A finished task opens as one page: what you asked, what the agent says it did, the tests and builds it ran, then every file it changed. A check reads "Passed" only when its output or exit code proves it, never because the agent said so. Comment on a line, and Mirador gathers your comments into one message for the conversation, which you send yourself. A file opens in your editor from its header, or at the exact line from the diff.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/review-dark.webp">
  <img src="docs/images/review-light.webp" alt="The To review page: three finished tasks on the left, then the request, the agent's report and three checks, one of which failed">
</picture>

**Run several agents on the same project.** Start a task in an isolated copy of the project (a git worktree) with its own branch, so two agents never edit the same files. Turn it on in the Launch button's menu; it is already ticked when another session is working in the project. Each copy is ready to work in: it takes your `.env` files, gets its own ports, and runs your setup commands before the agent starts (see [Isolated copies](#isolated-copies)). When it's done, open a pull request from it, merge it into your branch or delete it. Each takes a click, and Mirador tells you first what would be lost.

**Go from the copy to the merged pull request.** "To review" shows everything the copy changed since it left its branch, as git sees it, including what a script or another agent wrote. Below the files, write the commit message and the pull request, or ask the session's agent to suggest them, then commit, push and open the pull request in one click, or stop at the commit or the push. The output of your git hooks shows as they run. Once GitHub's checks pass, merge from there or from "Open work", then delete the copy.

**Decide how freely each agent works.** The Launch button's menu also sets the permissions of a session started in Mirador: Claude Code's own setting, Supervised, Edits accepted, Auto or Full access. The choice is for that session only, and the next one starts from Claude Code's setting again. Full access starts in an isolated copy unless you say otherwise, and stays marked wherever the session is listed. You can change the mode, the model and the effort later, even while Claude works; only full access waits for the end of its turn.

**Use your Claude plan, or an API key.** Your plan is the default. You can also save a key from Anthropic, DeepSeek, Kimi, Meta (Muse), Z.ai (GLM) or OpenRouter, which has GPT, Mistral, Grok, Gemini and most others behind one key. Their models then join the list when you launch a session in Mirador, each under the account that pays (see [API keys](#api-keys)).

**Keep a terminal beside the agent.** On the Mac, <kbd>⌃⌥T</kbd> opens your own shell under a conversation, in its project or its isolated copy, to start a server or run the tests by hand while the agent works. Open several in tabs; the sessions of one copy share them. A server keeps running when you quit Mirador, <kbd>⌥⌘Q</kbd> stops it, and deleting a copy tells you first what would stop. The agent doesn't see these terminals, and Mirador types nothing in them.

**Line up the next tasks.** Write them down per project while an agent works. When it finishes, Mirador offers the next one, and starts it when you click. It also points out an agent that looks stuck: the same command failing again and again, the same edit going back and forth, a conversation that is almost full.

**Finish what was started.** "Open work" gathers, for all your projects, what still needs checking by you, your open pull requests, the files nobody committed and the branches nobody pushed. Pull requests are read with [`gh`](https://cli.github.com), GitHub's command line, if you are signed in to it: Mirador keeps no GitHub key. On the Mac, a pull request that nothing holds back can be merged from its line, after a confirmation.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/open-work-dark.webp">
  <img src="docs/images/open-work-light.webp" alt="The Open work page: points to check in three projects, then pull requests, uncommitted files and branches to push">
</picture>

**Follow conversations in one place.** Read any recent session with its diffs, command output, tables, images and links. Search it, jump from one of your requests to the next, copy an answer or a block of code, list the files Claude changed, or fold its tools away to keep only the messages. See the sub-agents and background commands a session has running, and open one to read its conversation or its output. On the Mac, find a conversation by its title, its project or any word in it, and bookmark the conversations and answers worth coming back to. Dictate with your Mac's own speech recognition.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/chat-dark.webp">
  <img src="docs/images/chat-light.webp" alt="The chat: recent conversations on the left, Claude's plan and test results on the right">
</picture>

**Keep Mirador beside your editor.** On the Mac, detach a conversation into its own small window, which stays on top while you work, on any desktop. Open others in tabs, and drag a tab out to give it a window of its own. The notch detaches too: pull it down, and drop it on the screen you like.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/detached-dark.webp">
  <img src="docs/images/detached-light.webp" alt="Two small windows over the desktop: detached conversations in tabs, and the detached notch with a question and a permission">
</picture>

**Know where your plan goes.** Usage limits, tokens per day and per workspace, active time, and what the same tokens would have cost through the API, in your own currency (30 to choose from). Mirador keeps this history even after Claude Code cleans up its old conversations.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/activity-dark.webp">
  <img src="docs/images/activity-light.webp" alt="The Activity page: weekly totals, tokens per day, tokens per workspace and Claude plan usage">
</picture>

**Light or dark.** The window follows your Mac or the theme you pick. The notch has its own setting: dark by default, light, or the same as the app.

<table>
  <tr>
    <td width="50%"><img src="docs/images/notch-dark.webp" alt="The open notch in the dark theme"></td>
    <td width="50%"><img src="docs/images/notch-light.webp" alt="The open notch in the light theme"></td>
  </tr>
  <tr>
    <td><img src="docs/images/overview-dark.webp" alt="The Overview page in the dark theme"></td>
    <td><img src="docs/images/overview-light.webp" alt="The Overview page in the light theme"></td>
  </tr>
</table>

**And also:**

- Task progress for each session, read from a `STATUS.md` that Claude keeps up to date (optional rule).
- Your Linear issues inside Mirador, as a board or a list, in the colors they have in Linear: search them, choose which columns show, open one to read it in full, drag a card to change its state in Linear, change its priority or who it is assigned to. Link a workspace to a Linear workspace, team or project; filter by team, project, label or assignee.
- From a Linear issue to its pull request: **Launch with Claude** opens a new task with the request written for you to send, in the right workspace. In an isolated copy, the task works on the branch Linear suggests, so Linear's GitHub integration links the pull request and moves the issue by itself. The issues assigned to you wait in their workspace's task queue, and a review comment, an alert or an item to validate can become an issue.
- Live thumbnails of your editor windows (macOS, off by default).
- Follow-up messages sent to an open session from Mirador, with the model, the effort and Ultracode you pick for that conversation only (macOS, off by default).
- On Windows and Linux, a tray icon that tells you how many requests wait. On Linux, its menu also has **Quit and stop sessions**.
- Your "Always allow" rules in one place: filter them, remove them, or paste several at once.
- English and French.

## Compatibility

### Systems

| | macOS | Windows and Linux |
| --- | --- | --- |
| **Status** | Main platform, used every day | Experimental: not yet tried on real machines |
| **Version** | macOS 26 or later | Windows with WebView2, Linux with WebKitGTK 4.1 |
| **Requests appear in** | The notch, the island of the 2026 OLED MacBook Pro, or a capsule at the top of the screen on other Macs | A floating window that stays on top |
| **Overview, workspaces, chat, activity** | Yes | Yes |
| **Dictation** | Apple (on your Mac), ElevenLabs, Wispr Flow | ElevenLabs, Wispr Flow |
| **Detached conversations (windows and tabs), detached notch** | Yes | No (requests already have their floating window) |
| **Search across conversations, bookmarks** | Yes | No |
| **Sessions started in Mirador** | Keep running when it quits | Linux: keep running. Windows: stop with it |
| **Review page, isolated copies, pull requests, task queue, alerts, open work, Linear, API keys, tool updates** | Yes | Yes |
| **Terminals beside the agent, thumbnails, follow-up messages to a session open in the editor** | Yes | No |

Mirador is developed and tested on Apple silicon, on a MacBook Pro with a notch. Support for the island is built from its owners' published measurements and checked on a simulated screen; it has not been tried on the real machine yet. The package is built for Apple silicon; on an Intel Mac, build from source (untested).

### Editors and terminals

| | What works |
| --- | --- |
| **Cursor, VS Code** (and Insiders), **Windsurf, VSCodium, Kiro, Antigravity, Trae** | Everything, with the Claude Code extension installed. Cursor is the most tested. |
| **JetBrains IDEs** | Requests and session tracking. Mirador opens the project, but cannot fill in a prompt. |
| **Terminal, iTerm, Ghostty, Warp, WezTerm, kitty, Alacritty** | Requests and session tracking. Mirador brings the terminal back to the front. |

### Claude Code

Mirador works with the Claude Code you already use, on your existing Claude plan. **You don't need an API key.** Install the `claude` command-line tool as well as the editor extension: plan usage and sessions without an editor rely on it. Mirador was first tested with Claude Code 2.1.333.

#### API keys

To pay for some sessions by the token instead, save a key in **Settings › API keys**. The session is still the real Claude Code, started with that key:

| Key | Models |
| --- | --- |
| Anthropic | Claude |
| DeepSeek, Kimi, Meta, Z.ai | Their own: DeepSeek, Kimi K3, Muse, GLM |
| OpenRouter | The ones you pick in its list: GPT, Mistral, Grok, Gemini and others |

- **You choose who pays.** The model list shows your plan first, then each key, marked as billed by the token. **Default account** sets what a new session uses when you pick nothing; it is your plan until you change it. If a key is missing or refused, the session doesn't start: Mirador never falls back to another account.
- **A session keeps its account** when you stop it and continue it in Mirador, and shows it under the message field. If you resume it in your editor, it goes on with the account Claude Code uses there.
- **Only Claude models are supported by Anthropic in Claude Code.** DeepSeek, Kimi, Meta and Z.ai each document how to use theirs with it; OpenRouter only guarantees Anthropic's. OpenAI, Mistral and xAI offer no address Claude Code can talk to, which is why they go through OpenRouter.
- **Costs**: Mirador knows the prices of Claude models only. For the others, look at the provider's own page.

This was checked with the real `claude` against a test server, not yet with a paid session. If you use it, please [say how it went](https://github.com/elouanb7/mirador/issues).

### Codex

Mirador also shows your Codex sessions next to the Claude Code ones, marked "Codex": conversation, changed files and tokens. It only reads them for now: approvals and messages stay in Codex. To hide them, turn off **Show Codex sessions** in **Settings › AI tools**. This was built from Codex's source code and has not been tried on a real session yet. If you use Codex, please [say how it went](https://github.com/elouanb7/mirador/issues).

**Settings › AI tools** lists the tools Mirador works with, and whether each one is on your Mac. OpenCode, Gemini CLI, Cursor Agent, Mistral Vibe, Kimi Code, Grok CLI, Hermes, Muse Code, Devin, fx, Antigravity and GitHub Copilot CLI are listed as coming soon.

**Tool updates.** The same tab shows the version of each of these tools and the latest one, with **Update** next to it (Muse Code and fx excepted). A blue dot on **Settings** tells you when one is waiting. Turn on **Automatic** next to a tool to skip the click for that one; it is off by default. This matters most for Claude Code: when nobody opens `claude` in a terminal anymore, it no longer updates itself.

## Install

### macOS

Mirador needs macOS 26 or later on a Mac with Apple silicon.

1. Download `Mirador_<version>_aarch64.dmg` from the [latest release](https://github.com/elouanb7/mirador/releases/latest), open it and drag Mirador to Applications.
2. Open Mirador from Applications.

Keep the app in Applications **before** connecting Claude Code: the hooks point to a program inside it.

From version 0.3.0 on, Mirador is signed with an Apple Developer ID and notarized. If you come from an older version, macOS asks once more for Mirador's permissions and for access to its API keys in your keychain, because the signature changed. Later updates keep them.

**Updates.** From version 0.2.0 on, Mirador updates itself. At launch and then every hour, it looks for a new version on GitHub and downloads it in the background. Then **Install and relaunch** shows in the sidebar, the menu bar item and **Settings › General › Updates**. If you don't click it, the update installs when you quit Mirador. Before installing, Mirador checks each update against its own signing key. You can turn this off with **Automatic updates** in Settings. **Check for updates…** stays in the Mirador menu and in Settings. Version 0.1.0 can't update itself: install the latest version by hand once.

#### Build from source

You need:

- macOS 26 or later
- [Rust](https://rustup.rs) (stable)
- Xcode 27, or the Command Line Tools with the macOS 26 SDK

```sh
git clone https://github.com/elouanb7/mirador.git
cd mirador
apps/macos/bundle.sh                          # builds the Rust core, then the app
cp -R apps/macos/Mirador.app /Applications/
open /Applications/Mirador.app
```

Move the app to its final place **before** connecting Claude Code: the hooks point to a program inside it.

> [!TIP]
> Add a free "Apple Development" certificate in Xcode › Settings › Accounts before building. Without it, the app is signed ad hoc, and macOS may ask for keychain access and permissions again after each build.

A build from source also offers the released versions. To keep your own build, turn off **Automatic updates** in Settings.

### First launch

1. Mirador lists the editors it found. Keep the ones you use and choose where new sessions open.
2. Optionally, add Mirador's rules to your `CLAUDE.md`, so that Claude tracks its tasks in `STATUS.md`.
3. Click **Finish and connect Claude Code**. Mirador copies `~/.claude/settings.json` to `settings.json.bak`, then adds its hooks and its status line.
4. Start a Claude Code session. The next time it needs permission, the notch lights up: hover over it to answer.

macOS permissions are only needed for optional features:

| Permission | Used for |
| --- | --- |
| Accessibility | Bringing the exact editor window to the front, sending follow-up messages |
| Screen Recording | Live thumbnails |
| Microphone | Dictation |

### Windows and Linux

Download the package for your system from the [latest release](https://github.com/elouanb7/mirador/releases/latest):

- **Windows**: the `-setup.exe` installer, or the `.msi`. It is not signed yet: when Windows says it protected your PC, click **More info**, then **Run anyway**.
- **Linux**: the `.AppImage` (make it executable, then run it), or the `.deb` for Debian and Ubuntu.

Mirador looks for updates the same way at launch and every hour, and downloads them in the background. It installs one only when you click **Install and relaunch**. With the `.deb`, Linux then asks for your password.

Windows and Linux are experimental. If you try Mirador there, please [open an issue](https://github.com/elouanb7/mirador/issues) and say how it went.

#### Build from source

You need Rust 1.92 or later and Node 20.19 or later. On Debian or Ubuntu, also install the system libraries:

```sh
sudo apt-get install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev \
  libxdo-dev libssl-dev libasound2-dev patchelf file
```

Then build the app:

```sh
git clone https://github.com/elouanb7/mirador.git
cd mirador/apps/desktop
npm install
npm run app:build     # AppImage and .deb on Linux, NSIS and MSI installers on Windows
```

The packages are not signed and land in `src-tauri/target/release/bundle/`.

### Uninstall

Go to **Settings › General › Uninstall Mirador** before deleting the app. It removes the hooks, the status line and the `CLAUDE.md` rules from your Claude Code files, after copying each one, then quits. Your "Always allow" rules stay, since they belong to Claude Code. So do Mirador's data folder and its keys in the keychain, which you can delete yourself.

## How it works

Claude Code can call a program at each step of a session: these are its [hooks](https://code.claude.com/docs/en/hooks). Mirador installs a small one, `mirador-hook`.

```
Claude Code ──▶ mirador-hook ──▶ local socket ──▶ Mirador ──▶ notch
     ▲                                                          │
     └──────────────────────── your click ◀─────────────────────┘
```

For a permission, the hook waits for your answer and hands it back to Claude Code. If Mirador is closed or something goes wrong, the hook exits without deciding, and Claude Code behaves as if Mirador were not there. After about ten minutes without an answer, it also hands the request back to the editor.

A session started inside Mirador runs in a terminal held by `mirador-hook keeper`, a small process of its own. That is why it outlives Mirador quitting or updating (macOS and Linux): when Mirador opens again, it reconnects and finds the screen as it was. The keeper only carries what Claude Code writes and what you send; it answers nothing by itself. On the Mac, the terminals you open under a conversation are held the same way.

### Isolated copies

A copy lives in `~/.mirador/copies/<project>/<task>`, outside your repository, on a branch named `mirador/<task>`. Before your request goes to the agent, Mirador prepares it:

1. It copies the files git ignores that the copy needs, by default `.env`, `.env.*`, `CLAUDE.local.md` and `.claude/settings.local.json`. A file git tracks is never copied: the copy already has it from its branch.
2. It reserves ten free ports, from 41000 up, and passes the first one as `PORT` and `MIRADOR_PORT` to the setup commands and to the sessions and terminals opened in Mirador.
3. It runs the project's setup commands in the copy and writes their output to a log beside it. Your request waits in the chat meanwhile. If a command fails, you can read the log, prepare the copy again, launch anyway or delete the copy.

**Publish**, on "To review", works on the copy's own branch. It commits every file git doesn't ignore, and warns you about a new file whose name suggests a secret. It runs your git hooks, never forces a push, and never publishes the branch the copy started from. The pull request opens with `gh` on the repository's own GitHub remote: opening one from a fork isn't supported yet. With another host, Mirador stops at the push.

Deleting a copy runs its teardown commands first, as they were when the copy was prepared. If one fails, the copy is kept, and you choose whether to delete it without them.

A project describes its copies in `.mirador/config.toml`, committed with it. Every key is optional:

```toml
[copies]
files = [".env", ".env.*", "apps/*/.env"]  # ignored files each new copy takes from the project
setup = ["pnpm install"]                  # run in the new copy, in order
teardown = ["docker compose down"]         # run before the copy is deleted
ports = 10                                # ports reserved for each copy, 0 for none
by_default = "busy"                       # start new tasks in a copy: "busy", "always" or "never"
```

`"busy"` starts a new task in a copy when another session is working or waiting in the project, or when the task gets Full access. Commands written in a file of the repository come with every clone, so Mirador asks before running them, the first time and whenever they change. `.mirador/config.local.toml`, which you don't commit, overrides the project's file on your machine, and so does a personal file kept outside the repository. The **Settings** menu of the copy line, under the Launch field, opens or creates either file. Setup and teardown commands run in `sh`, and in `cmd` on Windows (so `%PORT%` there, not `$PORT`). They also receive `MIRADOR_PROJECT_PATH`, `MIRADOR_COPY_PATH`, `MIRADOR_TASK`, `MIRADOR_BRANCH`, `MIRADOR_BASE_BRANCH` and `MIRADOR_PORT_COUNT`.

## Privacy and safety

- **Nothing is approved without your click.** Mirador's code contains no automatic approval. How much Claude Code asks is the permission mode you pick for a session, passed on to it as is: Mirador never widens it, and never remembers Full access for the next one.
- **No message is sent to your sessions without you.** Suggestions and dictated text wait in the field until you press Enter. One button sends a message of its own, **Ask the agent for the text**, and you can read that message in the conversation.
- **Nothing is committed, pushed or merged without your click.** Mirador uses your own git and `gh`, with your settings and hooks.
- **Your data stays on your machine.** Mirador has no server, no account and no telemetry. Its history is a SQLite file in `~/Library/Application Support/Mirador` (`%APPDATA%\Mirador` on Windows, `~/.local/share/mirador` on Linux).
- **Your Claude Code files are only changed on request**, with a backup first for `settings.json` and `CLAUDE.md`.
- **A repository's own commands never run unasked.** Before a copy runs the setup or teardown commands of a project's `.mirador/config.toml`, Mirador shows them and asks, the first time and again whenever they change.
- **API keys live in the system keychain**, never in a file. A session paid with a key gets it through its environment, and only that provider receives it, whatever your Claude Code settings say.

Two features use Claude Code in the background, on your plan. You can turn both off in Settings:

- **Project picking.** When keywords are not enough to find the right workspace, Claude Haiku gets your request and the names, clients, keywords, descriptions and folder names of your workspaces, never their paths. It uses a few hundred tokens.
- **Plan usage.** Mirador asks Claude Code for your limits, as `/usage` does. No message is sent and no tokens are spent.

If costs show in another currency than the US dollar, Mirador also downloads the European Central Bank's public exchange rates, when it starts and every few hours. The request says nothing about you. With US dollars chosen in Settings, it is never made.

Mirador also looks up the latest version of the AI tools it finds on your machine, every 6 hours and when you open **Settings › AI tools**: on the npm registry, on PyPI or on GitHub, wherever the tool is published. The request says nothing about you. A tool is only updated when you click **Update**, or by itself if you turn on **Automatic** for it, and always with the tool's own command or the package manager that installed it.

To find updates, Mirador reads a small file on GitHub at launch and every hour: `appcast.xml` on the Mac, `latest.json` on Windows and Linux. GitHub sees your IP address, as with any download, and Mirador sends no system profile. To stop these checks, turn off **Automatic updates** in Settings.

Everything below is optional, and only runs once you save a key:

| Service | What for | What it receives |
| --- | --- | --- |
| Linear | Your issues, and the ones to start with Claude | Issue reads, and the changes and new issues you make |
| Anthropic | Faster project picking, suggested replies, dictation cleanup; the sessions you launch with this key | Your request and workspace list, the end of Claude's message, the dictated text; what these sessions read and write |
| DeepSeek, Kimi, Meta, Z.ai, OpenRouter | The sessions you launch with their key | What these sessions read and write |
| TypeSafe | Project picking, suggested replies | Your request and workspace list, the end of Claude's message |
| ElevenLabs or Wispr Flow | Dictation | The audio of each dictation |

When you add a model from OpenRouter, Mirador reads its public list of models. The request says nothing about you.

Project picking can also run locally, with Apple's on-device model or [Ollama](https://ollama.com).

## FAQ

**Does Mirador replace Cursor or Claude Code?**
No. It sits next to them. Claude Code does the work, your editor shows the code, and Mirador tells you who needs you.

**Is Claude's work billed differently?**
No, unless you choose to. Your sessions run in Claude Code, on your plan, and the amounts in Mirador only show what the same tokens would cost through the API. A session you launch with an [API key](#api-keys) is billed by the token, by that key's provider.

**A command ran without showing up in the notch. Why?**
Claude Code only asks when it needs to. Commands that your rules or the session's permission mode (Auto, Full access) already allow never reach Mirador.

**Requests no longer reach the notch.**
The app was probably moved or rebuilt elsewhere. Open **Settings › AI tools** and reconnect Claude Code.

**Accessibility is on, but Mirador says it isn't.**
macOS ties the permission to the app's signature. Remove Mirador from the list with **−**, then add it again with **+**. Switching it off and on is not enough.

## Development

| Folder | What it is |
| --- | --- |
| [`core/`](core) | The Rust core: hooks, local socket, SQLite, sessions, workspaces, project picking |
| [`hook/`](hook) | `mirador-hook`, the program Claude Code calls |
| [`cli/`](cli) | `mirador`, to run and test the core without the app |
| [`ffi/`](ffi) | The bridge between the core and the apps (UniFFI for Swift) |
| [`apps/macos/`](apps/macos) | The macOS app, in SwiftUI |
| [`apps/desktop/`](apps/desktop) | The Windows and Linux app, with Tauri 2 and React |
| [`docs/`](docs) | Design system, decisions and technical checks (in French) |

Anything that doesn't depend on the screen goes in the core, so that every app shares it.

### Run the checks

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --all
```

For the Windows and Linux app, run `npm run typecheck` and `npm run format:check` in `apps/desktop/`, then `cargo clippy --all-targets -- -D warnings` and `cargo test` in `apps/desktop/src-tauri/`, which is a separate Cargo workspace.

### Work on the macOS app

```sh
apps/macos/build-core.sh      # after any change in core/ or ffi/
open apps/macos/Package.swift # opens the project in Xcode
```

To try your changes with your real sessions, `apps/macos/dev.sh` builds **Mirador Dev** and puts it in your Applications folder, next to the released Mirador. Open it: the released app quits, and comes back when you quit Mirador Dev. It works on a copy of your data and needs no change to your Claude Code settings. It needs the released Mirador installed, since Claude Code's hooks call that one. The first time, macOS asks for its permissions and keychain access as for a new app.

`Mirador --render-previews <folder>` draws the notch in all its states to PNG files, and `--render-window-previews <folder>` does the same for the main window. Neither starts the app.

When a screen shown in this README changes, `scripts/readme-images/run.sh` redraws all its pictures, in English and with invented data.

### Work on the Windows and Linux app

`npm run app:dev` in `apps/desktop/` starts it in development, on macOS too.

### Try the core from the terminal

You can try Mirador on a single folder, without touching your global Claude Code settings:

```sh
cargo build --release
./target/release/mirador hooks install --settings <folder>/.claude/settings.local.json
./target/release/mirador serve       # leave it running
```

Start a Claude Code session in that folder. In another terminal, `mirador status` lists what is waiting, and `mirador allow <id>`, `deny <id>` or `answer <id> <choice>` replies. `mirador hooks uninstall --settings <file>` removes the hooks. The command line's help is in French for now.

To run a second Mirador next to the one you use, give it its own data folder and socket with `MIRADOR_DATA_DIR` and `MIRADOR_SOCKET`.

## Contributing

Bug reports, ideas and pull requests are welcome in the [issues](https://github.com/elouanb7/mirador/issues). On the Mac, **Help › Report a problem…** opens one with the version and build already filled in. Reports from Windows and Linux are especially useful.

- Code and comments are in English. Interface text is written in French and translated in [`core/locales/`](core/locales), where a test catches missing translations.
- To add a language, follow [`core/locales/README.md`](core/locales/README.md) (in French).
- Please run the checks above before opening a pull request.

## License

[MIT](LICENSE). Mirador is an independent project, not affiliated with Anthropic, Cursor or Linear. The Mac app includes [Sparkle](https://sparkle-project.org) for its updates and [SwiftTerm](https://github.com/migueldeicaza/SwiftTerm) for its terminals; their licenses are in the app, under `Contents/Resources/Licenses`.
