# Mirador

App de bureau open source, « tour de contrôle » des agents de code (Claude Code aujourd'hui, Codex et les autres ensuite), qu'ils tournent dans un éditeur, un terminal ou Mirador : elle fait remonter dans l'encoche du Mac ce qui attend l'utilisateur (autorisations, questions), range les sessions par workspace, et lance une nouvelle session dans le bon projet. Mac d'abord (SwiftUI), Windows et Linux ensuite sur le même cœur Rust.

## Sources de vérité

- `docs/cahier-des-charges.md` : le cahier des charges technique. Il fait foi pour l'architecture, le périmètre et le plan.
- `docs/charte/` : la charte graphique. `tokens.json` pour les valeurs (couleurs, typo, espacements), `README.md` pour les règles, `components/bundle.js` pour le rendu et le comportement attendus de chaque composant (référence React, à reprendre en SwiftUI avec les mêmes noms).
- En cas d'écart : le cahier des charges pour le comportement, la charte pour les valeurs.

## Où on en est

Lire `STATUS.md` en début de session. Une étape du plan par session ; en fin de session, mettre `STATUS.md` à jour (fait, à valider, suite).

## Architecture (résumé)

- `core/` : crate Rust `mirador-core` (pont avec les hooks, socket local, SQLite, registre et détection des workspaces, choix du projet, lanceur d'éditeur par système, client Linear).
- `hook/` : binaire Rust `mirador-hook`, appelé par les hooks de Claude Code ; il transmet l'événement au cœur par le socket et, pour une autorisation, attend la décision.
- `cli/` : binaire `mirador` (commande `mirador status`) pour tester le cœur sans interface.
- `apps/macos/` : app SwiftUI (encoche, fenêtre), cœur branché par UniFFI. macOS 26 minimum.
- `apps/desktop/` : app Tauri pour Windows et Linux (V1.2).

## Règles

- Ne jamais modifier `~/.claude/settings.json` sans accord explicite dans la conversation, et toujours après une copie `settings.json.bak`.
- Mirador ne répond jamais à une demande d'autorisation sans clic de l'utilisateur. Le mode d'autorisation d'une session, du supervisé à l'accès complet, est choisi par l'utilisateur au lancement et transmis à l'agent ; Mirador ne l'élargit jamais de lui-même.
- Mirador ne fait jamais travailler Claude de lui-même : pas d'Agent SDK, pas de `claude -p` pour coder, aucun message envoyé sans l'utilisateur. Exceptions prévues, en option : le choix du projet par Claude Haiku, la « Réponse proposée » (Jev et Haiku proposent un texte, rien ne part sans ↩) et la relecture de la dictée par Haiku. Les « sessions sans éditeur » lancent le vrai Claude Code interactif dans un terminal de Mirador : sur Mac, c'est le lancement par défaut d'une nouvelle tâche (l'éditeur reste dans le menu de « Lancer ») ; sous Windows et Linux, encore un essai désactivé par défaut. La demande en est le premier message, envoyé par le ↩ de l'utilisateur, et chaque message suivant y est tapé et envoyé par lui.
- Plusieurs outils dès la conception : une nouvelle page ou un nouveau type du cœur ne suppose jamais que l'agent est Claude Code. Ce qui lui est propre reste dans son module.
- Plusieurs agents sur un même projet, chacun dans sa copie de travail git : Mirador ne crée, ne fusionne et ne supprime une copie que sur clic de l'utilisateur, et ne supprime jamais un travail non commité sans le dire.
- L'abonnement reste le mode par défaut. Un mode API (au token), en option et choisi par session, est prévu plus tard ; un agent chef qui répartit le travail aussi. Ni l'un ni l'autre ne se code sans l'accord d'Elouan.
- Hook absent, socket fermé, message inattendu : `mirador-hook` sort vite, sans décision, et Claude Code se comporte comme sans Mirador.
- Code et identifiants en anglais ; textes de l'interface, docs et commits en français.
- Tout texte affiché passe par `tr` (Swift), `t` (TypeScript) ou `tr!` (Rust), avec sa traduction dans `core/locales/en.json` : voir `core/locales/README.md` ; `cargo test -p mirador-core --test i18n_catalog` le vérifie.
- Tout ce qui ne dépend pas de l'écran va dans le cœur Rust, jamais dans l'app Swift : la version Windows/Linux ne doit avoir que son interface à écrire.
- Chaque page prend toute la largeur de la fenêtre, sans plafond, avec la même marge à droite qu'à gauche : `WindowPage` en Swift, `.frame(maxWidth: .infinity)` si la page a sa propre mise en page, aucun `max-width` de page en CSS. Seul un texte ou un champ peut avoir une largeur maximale. Regarder toute nouvelle page en très grand : `MIRADOR_PREVIEWS_WIDTH=2200 Mirador --render-window-previews <dossier>`. Exception : Réglages, un formulaire.
- `README.md` est la vitrine du projet, en anglais. À chaque mise à jour visible (écran, réglage, compatibilité, installation), vérifier qu'il dit encore vrai et que ses captures (`docs/images/`) montrent l'app telle qu'elle est ; les refaire avec `scripts/readme-images/run.sh` si un écran montré a changé.
- Dépôt public à terme : aucun secret, aucun chemin personnel en dur dans le code (les chemins de l'utilisateur viennent des réglages).
