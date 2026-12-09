# Mirador

La tour de contrôle de tes sessions Claude Code.

Mirador surveille toutes les sessions Claude Code ouvertes dans Cursor ou VS Code. Quand une session attend une autorisation ou une réponse, l'encoche du Mac te le dit, et tu réponds sans changer de fenêtre. Les sessions sont rangées par projet, et une nouvelle demande part directement dans le bon workspace.

Mirador ne fait pas travailler Claude à ta place : il écoute les hooks de Claude Code et ouvre l'éditeur au bon endroit. Tout reste dans ton abonnement Claude et sur ta machine.

**État :** en construction. macOS d'abord, Windows et Linux ensuite.

**Langues :** français et anglais (Réglages › Général › Langue ; par défaut celle du système). Pour en ajouter une : `core/locales/README.md`.

## Ce qu'il y a dans le dépôt

| Dossier | Rôle |
| --- | --- |
| `core/` | `mirador-core`, le cœur en Rust : décodage des hooks, socket local, base SQLite, sessions et demandes, détection des workspaces. |
| `hook/` | `mirador-hook`, appelé par Claude Code à chaque événement. Mirador fermé, il sort aussitôt sans rien décider. |
| `cli/` | `mirador`, pour faire tourner le cœur et le tester sans l'app. |
| `apps/desktop/` | L'app Windows et Linux (Tauri 2) : icône dans la zone de notification, fenêtre flottante des demandes, fenêtre principale, sur le même cœur. |
| `core/locales/` | Les traductions de l'interface, partagées par le cœur et les deux apps. |
| `docs/` | Vérifications de l'étape 1 et charte graphique. |

## Essayer le cœur

Il faut Rust (stable).

```sh
cargo build --release
./target/release/mirador serve            # le cœur, comme le fera l'app
./target/release/mirador status           # ce qui t'attend, et les sessions de la semaine
```

Pour brancher Claude Code sur un seul dossier de test, sans toucher `~/.claude/settings.json` :

```sh
./target/release/mirador hooks install --settings <dossier>/.claude/settings.local.json
```

Ouvre ce dossier dans Cursor et lance une session Claude. Quand elle demande une autorisation, `mirador status` affiche la demande, et tu réponds avec `mirador allow <n°>`, `mirador always <n°>`, `mirador deny <n°>`, ou `mirador answer <n°> <choix>` pour une question. `mirador release <n°>` rend la demande à l'éditeur. `mirador hooks uninstall --settings …` retire les hooks ; une copie `.bak` est faite avant chaque écriture.

`mirador workspaces` liste les workspaces détectés (récents de Cursor et de VS Code, dossiers de Claude Code). `mirador scan-roots ~/Code` ajoute un dossier de code à parcourir.

Les variables `MIRADOR_DATA_DIR` et `MIRADOR_SOCKET` déplacent la base et le socket, pour essayer sans toucher l'installation habituelle.

## L'app Mac

Il faut macOS 26 et Xcode 27 (ou les Command Line Tools avec le SDK macOS 26).

```sh
apps/macos/build-core.sh      # le cœur Rust et ses liaisons Swift (UniFFI)
apps/macos/bundle.sh          # fabrique apps/macos/Mirador.app, mirador-hook rangé dedans
open apps/macos/Mirador.app
```

Le code Swift s'ouvre dans Xcode par `apps/macos/Package.swift`. `Mirador --render-previews <dossier>` dessine l'encoche dans ses états, en PNG, sans toucher l'écran.

Pour brancher un dossier de test sur l'app : `mirador hooks install --settings <dossier>/.claude/settings.local.json --hook apps/macos/Mirador.app/Contents/Helpers/mirador-hook`.

## Windows et Linux

L'app de `apps/desktop/` est une coquille Tauri 2 autour du même cœur Rust (`mirador-ffi`, pris comme bibliothèque Rust) ; l'interface (React, TypeScript, Vite) lit la charte directement dans `docs/charte/`. Il faut Rust 1.92 ou plus, Node 20.19 ou plus, et sous Linux les bibliothèques de WebKitGTK (`libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `libxdo-dev`).

```sh
cd apps/desktop
npm install
npm run app:dev       # fabrique mirador-hook (le binaire livré avec l'app), puis lance l'app en développement
npm run app:build     # paquets : AppImage et .deb sous Linux, NSIS et MSI sous Windows (sans signature)
```

Pour essayer à côté d'un Mirador déjà lancé, déplacer la base et le socket : `MIRADOR_DATA_DIR=<dossier> MIRADOR_SOCKET=<chemin court> npm run app:dev`. Sous macOS, l'app ne sert qu'au développement : elle n'y prend pas le raccourci global, que garde l'app Mac.

Contrôles : `npm run typecheck`, `npm run format:check`, et dans `src-tauri/` `cargo clippy --all-targets -- -D warnings` et `cargo test`. `src-tauri` n'est pas membre du workspace Cargo de la racine : il a son propre `target/` et son propre `Cargo.lock`. Le workflow `.github/workflows/desktop.yml` fabrique les paquets sur Ubuntu 22.04 et Windows, et les joint à un brouillon de release pour chaque tag `v*`.

## Tests

```sh
cargo test --all
```

La CI lance le formatage, clippy et les tests sur macOS, Linux et Windows.

Licence MIT.
