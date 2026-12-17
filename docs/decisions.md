# Décisions prises en construisant

Ce que l'implémentation a tranché ou précisé par rapport au cahier des charges. Chaque ligne est à reporter dans le cahier, ou à refuser.

## Pont avec Claude Code (étape 2)

| Sujet | Cahier des charges | Fait | Pourquoi |
| --- | --- | --- | --- |
| Questions de Claude | `PreToolUse` sur `AskUserQuestion` | `PermissionRequest` sur tous les outils, `AskUserQuestion` compris | C'est la voie des apps MIT et elle est testée ; l'éditeur garde son dialogue affiché en parallèle. |
| Toujours autoriser | Règle dans la décision, sinon écriture dans `~/.claude/settings.json` | Règle dans la décision seulement : la suggestion de Claude Code, telle quelle | Claude Code écrit la règle lui-même (vérifié) ; Mirador n'écrit jamais `settings.json` pour ça. |
| Hooks écoutés | 7 événements | Plus `PostToolUse`, `PostToolUseFailure`, `SubagentStop` | Une demande réglée dans l'éditeur doit quitter l'encoche : le hook qui attend n'est pas tué par Claude Code. |
| Rapprocher une demande | — | Par `session_id`, `agent_id`, `tool_name` et `tool_input` | `PermissionRequest` n'a pas de `tool_use_id` ; les sous-agents partagent le `session_id` du parent. |
| Ordre des événements | — | Enregistrés dans l'ordre d'arrivée sur le socket | Deux événements rapprochés (outils en parallèle) ne doivent pas s'inverser. |
| Délai | 10 min, réglable | Hook `PermissionRequest` déclaré à 600 s ; `mirador-hook` part seul, sans décision, à 590 s | Il sort proprement avant que Claude Code ne le tue. |
| `ExitPlanMode` | — | « Autoriser » renvoie l'entrée telle quelle dans `updatedInput` | La doc des hooks l'exige pour cet outil. |
| Session : terminal ou éditeur | — | `CLAUDE_CODE_ENTRYPOINT` lu par le hook (`claude-vscode`, `cli`) | Pour savoir où rouvrir une session. |
| Message de refus | — | « Refusé depuis Mirador. » (« Denied from Mirador. » en anglais : langue de Mirador) | Claude le lit mot pour mot. |
| Demandes qui passent seules | — | Une demande d'autorisation ne s'affiche (encoche, fenêtre, son) qu'après 1 s d'attente, 3 s en mode auto ; le hook, lui, attend dès l'arrivée | Retour d'Elouan : rien ne doit passer furtivement dans l'encoche. Une demande réglée avant (dans Cursor, ou par Claude Code lui-même) n'apparaît jamais. |

## Détection des workspaces

Les workspaces suivent ce que tu ouvres dans Cursor ou VS Code, pas les dépôts git.

- Un dossier ouvert dans l'éditeur est un workspace, même s'il ne contient que d'autres projets. `Commissions`, ouvert tel quel, donne un seul workspace, et ses dépôts (`backend`, `frontend`…) sont listés dedans.
- Un dossier trouvé ailleurs (sessions Claude Code, dossiers de code) et rangé dans un dossier ouvert en fait partie, même s'il a son propre `.git`. Il ne reste à part que s'il a lui-même été ouvert seul dans l'éditeur.
- Quand deux workspaces s'emboîtent (`Commissions`, et `Commissions/frontend` ouvert seul), les deux existent. Une session va au plus précis : lancée dans `frontend`, elle va à `frontend` ; lancée dans `backend`, elle va à `Commissions`.
- Un `.code-workspace` prend les dossiers qu'il liste et ce qu'ils contiennent, même un dossier aussi ouvert seul : `atelier.code-workspace` prend `atelier-vitrine` et `clarte-play`.
- Hors des dossiers ouverts, rien ne change : un dossier qui ne contient que d'autres projets (`~/Code`) n'est pas proposé, et un dossier rangé dans un autre reste à part s'il a son propre `.git`.
- Les dossiers d'un dossier ouvert : lui-même d'abord, puis les dépôts git qu'il contient, sur deux niveaux. Les copies de travail git (`_worktrees/…`) n'y sont pas. Ouvrir le workspace ouvre ce dossier (ou le `.code-workspace`), et `STATUS.md` est lu dans ce dossier.
- Une nouvelle détection retire les suggestions qu'elle ne trouve plus. Les workspaces validés, épinglés ou masqués restent.
- Le client est deviné par le dossier parent, sauf les noms génériques (`Code`, `Projects`, `dev`…).
- Ignorés : dossier personnel, dossiers de code des réglages, dossiers temporaires, `~/.claude`, chemins disparus, fichiers isolés, entrées distantes.
- Pas de règle automatique pour les dossiers emboîtés (choix d'Elouan) : tout est détecté, et chacun choisit à la main.
  - **Épingler** : le workspace passe en tête de la barre latérale (section « Épinglés ») et juste après ce qui attend dans la vue d'ensemble. Épingler vaut validation : la détection ne le retire plus.
  - **Masquer** (l'ancien « Écarter ») : le workspace sort des listes, n'est plus proposé, et ses sessions vont au workspace qui le contient. `Commissions/frontend` masqué, ses sessions vont à `Commissions`. « Afficher », dans Réglages › Workspaces, le remet en place (validé) et il reprend ses sessions.
  - Après chaque changement du registre, toutes les sessions sont rattachées de nouveau, pas seulement celles sans workspace.
  - Sur ce Mac : `Atelier` (le dossier `~/Code/Atelier` ouvert tel quel en octobre) est à masquer si Elouan n'en veut pas ; le groupe de dossiers choisis est `atelier.code-workspace`, déjà détecté sous le nom `atelier`.
- **Copies de travail git** (`git worktree add`, par exemple `Atelier/_worktrees/…`) : une session lancée dedans va au workspace du dépôt principal, comme pour `.claude/worktrees/`. Le `.git` de la copie (un fichier `gitdir: <dépôt>/.git/worktrees/<nom>`) donne le dépôt.

## App Mac (étape 3)

- **Paquet Swift** (`apps/macos/Package.swift`, ouvrable dans Xcode) et script `bundle.sh` qui fabrique `Mirador.app`, plutôt qu'un projet `.xcodeproj` écrit à la main. `mirador-hook` est rangé dans `Mirador.app/Contents/Helpers/`.
- **Couleurs** : un script lit `tokens.json` et génère un fichier Swift (clair et sombre), tant que la licence Xcode n'est pas acceptée (pas d'`actool`, donc pas de Color Sets). À repasser en Color Sets ensuite, comme le veut la charte.
- **Encoche repliée sur un Mac à encoche**, après le premier essai d'Elouan, qui a trouvé que les ailes cachaient des menus. Une app ne peut pas faire décaler les menus d'une autre : la seule parade est de couvrir le moins possible.
  - Au repos, l'encoche garde la taille exacte du matériel. Elle est invisible et ne cache rien. C'est un écart à la charte, qui voulait le symbole et l'anneau au repos ; Claude Island fait pareil.
  - Quand une demande attend, deux ailes de 34 px : le symbole, puis le nombre et la pastille. Le libellé complet (« 2 demandes ») ne tient pas et apparaît à l'ouverture.
- **Identifiant de l'app** : `app.mirador.Mirador`, provisoire. À choisir avant la publication.
- **« Ouvrir dans Cursor »** : rend la demande à l'éditeur et rouvre le workspace avec `open -a Cursor`. Mettre la bonne fenêtre devant (Accessibilité) vient avec l'étape 5.
- **Barre latérale** : « Linear » sous « Vue d'ensemble », avec le nombre de mes issues à faire (assignées, état « à faire ») sans Claude dessus, en `ink-3` (`.mi-side-num`), jamais en orange : rien n'y attend de réponse. **Liste** : les mêmes issues, un tableau par état dans l'ordre des colonnes.
- **Changer d'état** : une carte glissée sur une autre colonne, ou « Passer en » dans son menu, change son état dans Linear (l'état de ce nom dans l'équipe de l'issue ; une colonne que son équipe n'a pas refuse la carte). La carte bouge tout de suite, puis Linear est prévenu ; s'il refuse, elle revient et la phrase le dit (« ELO-142 reste en Todo : … »). « Lancer avec Claude » reste sur les cartes pas encore commencées ; pour une issue déjà en cours, il est dans son menu.
- **Ajouter un workspace Linear depuis la page** : un bouton dans l'en-tête (et « Ajouter une clé Linear » sur la page vide) ouvre un dialogue où coller la clé ; elle suit le même chemin que dans Réglages › Clés API (vérifiée, puis gardée avec les autres).
- **Dock et barre des menus** : deux réglages, « Icône dans le Dock » et « Icône dans la barre des menus », activés par défaut. Avec l'icône du Dock, Mirador y reste quand sa fenêtre est fermée, comme Discord, et un clic rouvre la fenêtre. Un Mac sans encoche garde l'icône de la barre des menus quand les deux sont coupés, sinon Mirador n'aurait plus d'entrée visible.

## Vocabulaire (après la relecture d'Elouan)

La charte demandait le tutoiement et quelques mots familiers. Elouan veut un ton professionnel, sans pronom : « Claude pose une question. » plutôt que « Claude te pose une question. ». Reporté dans la charte (`README.md`, « Ton et rédaction », états, barre latérale). `components/bundle.js` garde les anciens mots : c'est une référence de rendu, les mots viennent du cœur.

| Avant | Maintenant |
| --- | --- |
| « Tout roule » (encoche, barre d'outils, barre des menus) | « Aucune demande » |
| « À toi » (état d'une session qui attend) | « En attente » |
| « Besoin de toi » (titre de section) | « En attente » |
| « Rien ne t'attend. » | « Aucune demande en attente. » |
| « Brancher / Débrancher Claude Code » | « Connecter / Déconnecter Claude Code » |
| « Relire les récents » | « Détecter les workspaces » |
| « Écarter » / « Écartés » / « Rétablir » (workspaces) | « Masquer » / « Masqués » / « Afficher » |
| Consignes à l'impératif (« Choisis-le ci-dessous. », « Écris la demande… ») | Tournures sans pronom (« À choisir ci-dessous. », « Saisir la demande… ») |

Les boutons gardent l'infinitif, verbe d'abord : « Autoriser », « Refuser », « Ouvrir dans Cursor ».

## Vignettes et message de suivi (V2)

Deux réglages dans Réglages › « Fenêtres de Cursor », désactivés par défaut.

**Vignettes en direct**

- **Quelle fenêtre pour quel workspace** : décidé par le cœur (`core/src/editor_windows.rs`), pour que Windows et Linux fassent pareil. Cursor titre ses fenêtres « onglet actif — racine », la racine étant le nom du dossier ou celui du `.code-workspace` suivi de « (Workspace) ». Sur ce Mac : « Projet depuis le zip — mirador », « Borne verticale mairie d… — atelier (Workspace) ».
  - Points : fichier affiché (`AXDocument`) dans un des dossiers, 100 ; racine du titre = racine ou nom du workspace, 20 ; une autre partie du titre, 10 ; nom d'un sous-dossier, 4 ; mot entier ailleurs dans le titre, 2.
  - Chaque fenêtre va au workspace qui lui correspond le mieux, et chaque workspace reçoit une fenêtre au plus (celle de devant en cas d'égalité). `Commissions/frontend` ouvert seul va au workspace `frontend` s'il existe, sinon à `Commissions`.
  - Deux workspaces au même nom (`client-a/app`, `client-b/app`) : sans `AXDocument` pour les départager, la fenêtre ne va à aucun. Mieux vaut pas de vignette qu'une fausse, et « Ouvrir dans Cursor » ouvre alors le dossier, ce qui retrouve la bonne fenêtre.
  - Les workspaces masqués comptent : une fenêtre ouverte sur l'un d'eux n'est pas prise pour celle d'un autre.
  - Les règles de `WindowRaiser.swift` (Swift) ont rejoint le cœur. « Ouvrir dans Cursor » suit les mêmes règles que les vignettes.
- **Capture** : ScreenCaptureKit (`SCScreenshotManager.captureImage`), image de 720 px de large au plus, sans ombre ni pointeur.
  - Toutes les 2 s, seulement quand la fenêtre de Mirador est à l'écran : visible, pas réduite, pas cachée par d'autres fenêtres (état d'occultation d'AppKit). Sinon la boucle s'arrête. Et seulement quand Mirador est l'app active : avec F3, Mission Control montre toutes les fenêtres, et capturer celles de l'éditeur pendant son animation la faisait saccader.
  - Seulement ce que la page montre : toutes les fenêtres sur la vue d'ensemble, une seule sur la page d'un workspace, aucune ailleurs (Réglages…).
  - La liste des fenêtres vient de CoreGraphics (environ 20 ms sur ce Mac). Celle de ScreenCaptureKit (290 ms avec 1 900 fenêtres ouvertes) n'est relue que quand une nouvelle fenêtre de l'éditeur apparaît.
  - Une fenêtre sur un autre Bureau se capture, une fenêtre réduite aussi (image entière, mesuré). Une capture qui échoue (plein écran ailleurs) garde la dernière image.
  - Pendant qu'une fenêtre se réduit dans le Dock ou en ressort (environ 0,5 s), la capture la montre déformée. Mesuré sur une fenêtre de test : de 18 à 79 % de l'image transparente, contre 0,3 à 2 % pour une fenêtre Cursor au repos. Mirador écarte une image quand la fenêtre a bougé ou changé de taille pendant la capture (position lue avant et après), ou quand plus de 8 % de l'image est transparente. La dernière image reste alors. Sur un aller-retour réduire et restaurer : 20 images écartées, aucune image déformée gardée.
  - Pendant l'animation, la fenêtre devient trop petite pour la liste (moins de 320 × 200) : sa vignette reste tant que la fenêtre existe.
- **Où** : en haut de la carte du workspace (vue d'ensemble) et en haut de sa page, avec « Fenêtre Cursor en direct, rafraîchie toutes les 2 s. ». Un clic sur l'image fait « Ouvrir dans Cursor » ; ailleurs, la carte ouvre toujours la page. Rien du tout quand le réglage est coupé ou qu'aucune fenêtre ne correspond.
- **Autorisation** : « Enregistrement de l'écran » est demandée au clic qui active le réglage, jamais au lancement. Avant toute capture, Mirador vérifie sans rien demander (`CGPreflightScreenCaptureAccess`). Refusée : la ligne du réglage le dit, avec « Ouvrir Réglages Système ». macOS demande en général de relancer Mirador après l'avoir accordée.

**Message de suivi depuis Mirador**

- Un champ « Message à Claude » et « Envoyer » sous chaque session lancée dans l'extension, sur la page du workspace. Rien pour une session du terminal.
- **Le cœur vérifie avant** (`core/src/follow_up.rs`) : réglage actif, session dans l'éditeur, message non vide, 5 000 caractères au plus, sans caractère de contrôle. Un message qui commence par « / » est refusé : l'extension le prendrait pour une commande (`/clear` vide la conversation).
- **Touche d'envoi** : ↩, ou ⌘↩ quand `claudeCode.useCtrlEnterToSend` est activé dans les réglages de Cursor (lus par le cœur).
- **Étapes** : la fenêtre de la session devant (Accessibilité), puis le lien de l'extension `session=<id>` pour ramener son onglet. La zone de saisie de l'extension est trouvée par son nom accessible, « Message input » (lu dans le code de l'extension 2.1.335). Cursor est une app Electron : Mirador lui demande d'exposer son arbre d'accessibilité (`AXManualAccessibility`) le temps de l'envoi.
- **Garde-fous** : rien n'est tapé si l'une de ces conditions manque.
  - Cursor est l'app au premier plan (vérifié par son identifiant).
  - La fenêtre attendue est sa fenêtre active.
  - La zone de saisie a le focus et elle est vide : un brouillon n'est jamais envoyé avec le message.
  - Plusieurs conversations visibles dans la fenêtre : rien n'est tapé.
- **Collage, puis ↩** : le texte passe par le presse-papiers (⌘V), puis le presse-papiers de l'utilisateur est remis. ↩ ne part que si la zone contient exactement le message, avec la même fenêtre et la même zone toujours actives. Les touches sont envoyées au seul processus de Cursor (`CGEvent.postToPid`) : une autre app passée devant entre-temps ne reçoit rien. Pas de repli vers l'envoi global des touches, par prudence.
- **Risque restant** : rien ne prouve que la conversation affichée est celle de la session. Mirador laisse 1,5 s à l'extension après le lien, et préfère la zone qui a le focus. Le titre d'une session dans Mirador (sa première demande) n'est pas celui de l'onglet dans Cursor : il ne peut pas servir de preuve.
- **Non testé en vrai** : écrit et relu, jamais essayé sur les fenêtres Cursor d'Elouan (il aurait tapé dans ses sessions). À essayer dans un dossier jetable, avec une session de test.

## Windows et Linux (V1.2)

- **Tauri 2, le cœur pris comme bibliothèque Rust.** `apps/desktop/src-tauri` dépend de `mirador-ffi` (et de `mirador-core` pour deux mots et le dossier de données) par chemin, sans UniFFI : `src-tauri/src/views.rs` traduit les vues du cœur en JSON pour l'interface, sans décider ni écrire un mot que le cœur a déjà. Le crate est exclu du workspace de la racine (`exclude`) : son `target/` et son `Cargo.lock` sont à lui, et `cargo test --all` reste rapide.
- **Interface React + TypeScript + Vite**, avec les composants de la charte sous les mêmes noms (`Mark`, `Button`, `StatusBadge`, `Toggle`, `Segmented`, `RequestCard`, `WorkspaceCard`, `CommandBar`, `Notch`, `Toast`) et les classes de `bundle.css`. `tokens.css` et `bundle.css` sont lus directement dans `docs/charte/`, sans copie. Les composants sont réécrits en TSX plutôt que repris de `bundle.js` : la référence garde le tutoiement et des mots d'avant la relecture (« À toi », « Tout roule »), et ses données sont factices.
- **Fenêtre flottante = l'encoche ouverte** : fond `notch-bg`, cartes `RequestCard` ton « notch », « + 2 dans Mirador » au-delà de « Cartes affichées ». Sans cadre, toujours devant, hors barre des tâches, en haut au centre de l'écran principal (zone de travail), à la hauteur de son contenu. Elle ne prend pas le focus (`focusable: false`) : un clic y répond sans quitter l'éditeur. Elle monte à l'arrivée d'une nouvelle demande, se cache quand plus rien n'attend ; « Réduire » la cache jusqu'à la suivante.
- **Réglages de l'encoche, côté Windows et Linux** : section « Fenêtre flottante » avec le son et « Cartes affichées ». « Ouvrir au survol » et son délai n'ont pas d'objet sans encoche et ne sont pas montrés.
- **Icône de la zone de notification dessinée en code** : le symbole mono sur le noir de l'encoche, plus une pastille de la couleur du signal quand quelque chose attend ; info-bulle « Mirador · 2 demandes » (mot du cœur). Menu : « Ouvrir Mirador », le nombre de demandes (ouvre la fenêtre flottante), « Quitter Mirador ». Clic gauche (Windows) : la fenêtre flottante s'il y a des demandes, sinon la fenêtre principale ; sous Linux, l'icône n'a que son menu.
- **Dock et barre des menus, traduits** : « Icône dans la barre des tâches » (`show_in_dock`) réduit la fenêtre au lieu de la cacher à la fermeture ; « Icône dans la zone de notification » (`show_in_menu_bar`). Les deux coupés, l'icône de notification reste : il faut une porte d'entrée.
- **Raccourci global** : stocké comme sur Mac (« ⌃⌥Space »), lu et affiché à la manière du système (« Ctrl + Alt + Espace ») ; la saisie accepte « Ctrl+Alt+Espace », « Ctrl+Maj+K ». Il faut Ctrl, Alt ou Super. Sous macOS (développement seulement), il n'est pas enregistré : l'app Mac garde le même.
- **Éditeur** : réglage « Éditeur » (Cursor ou VS Code) dans Général ; les boutons disent « Ouvrir dans VS Code » quand il est choisi (nom donné par le cœur).
- **Police** : Segoe UI Variable sous Windows, celle du bureau sous Linux, Inter embarquée en secours ; mono : Cascadia Mono, Consolas, DejaVu Sans Mono.
- **`mirador-hook` livré avec l'app** (sidecar Tauri, fabriqué par `npm run hook`). Dans une AppImage, il est copié dans le dossier de données (`~/.local/share/mirador/bin/`) : l'image est montée ailleurs à chaque lancement, et `settings.json` doit viser un fichier qui reste.
- **Paquets sans signature** : AppImage et .deb (Ubuntu 22.04, pour la glibc), NSIS (installation par utilisateur, en français) et MSI ; WebView2 installé au besoin. Identifiant `app.mirador.desktop`, provisoire comme celui du Mac. Lancement à la connexion par le module autostart de Tauri, avec `--background` (zone de notification, sans fenêtre).
- **Pas encore essayé sous Windows ni Linux** : construit et vérifié sur ce Mac en développement (autoriser, toujours, refuser, questions à choix multiple, barre de commande, réglages, clair et sombre). Restent à voir sur place : focus de la fenêtre flottante, clic gauche sur l'icône, raccourci global, lanceurs de l'éditeur, paquets.

## Linear (V1.1)

- **Tout dans le cœur** : `core/src/linear/` (client GraphQL, trousseau, routage, colonnes, liens, lecture périodique, « Lancer avec Claude ») ; `ffi/src/linear.rs` ne fait que traverser le pont. L'app Mac dessine (`apps/macos/Sources/Mirador/Linear/`), l'app Windows et Linux n'aura que ça à faire.
- **Clé** : dans le trousseau du système par le crate `keyring` (service « Mirador », compte « linear »), jamais dans SQLite. Vérifiée auprès de Linear (`viewer`) avant d'être enregistrée : une clé refusée n'est pas gardée. Lue une fois par lancement, par le fil de lecture et jamais par celui de l'interface (macOS peut demander l'accord avant de répondre, et le redemande après chaque nouvelle fabrication de l'app signée ad hoc), puis gardée en mémoire. `keyring` 3 plutôt que 4 : la 4 exige Rust 1.88, le dépôt annonce 1.85. Sous Linux, libdbus est compilée avec le crate (`vendored`) : aucun paquet système à installer.
- **HTTPS** : `ureq` avec rustls et les racines de Mozilla (webpki-roots).
- **Lecture** (14 décembre, demande d'Elouan : « je veux comme sur Linear ») : toutes les issues, tous états compris (terminées, annulées, bloquées…), sans label obligatoire. Chaque colonne est lue à part, par pages de 50 demandées à Linear avec les filtres et le tri de la page ; la page suivante d'une colonne est lue quand on arrive en bas (« Voir plus » sinon). Ensuite, toutes les 60 s fenêtre ouverte (5 min sinon), seulement les issues modifiées depuis la dernière lecture, archivées comprises (elles quittent le tableau) ; au-delà de 200 changements, tout est relu. Une lecture ratée garde les issues de la précédente et affiche une phrase courte (« Linear injoignable : vérifier la connexion. »).
- **Plusieurs workspaces Linear** (10 décembre, demande d'Elouan) : une clé Linear appartient à un compte dans un seul workspace Linear (schéma de l'API : `organization` rend « the workspace associated with your credentials »), donc une clé par workspace Linear, toutes lues à chaque passage. Elles tiennent dans le même élément du trousseau (compte « linear », un objet JSON avec le nom de chaque workspace) : macOS ne demande l'accord qu'une fois, et les noms s'affichent hors ligne. Une clé seule, enregistrée avant, est relue telle quelle et complétée à la première lecture. Une nouvelle clé du même workspace Linear remplace l'ancienne. Un élément illisible n'est jamais écrasé. Une clé refusée n'arrête pas les autres : ses dernières issues restent et la phrase d'erreur nomme son workspace.
- **Relier un workspace à Linear** : sur la page du workspace, « Relié à » (un workspace Linear entier, ou une de ses équipes) puis « Projet », choisis dans les équipes et projets lus avec les clés (une fois par heure) au lieu d'être tapés ; gardés dans `linear_routes` (migration 3, colonne `organization` en migration 15), à part de `linear_team` et `linear_label` que la détection réécrit depuis `mirador.json`. Les choix se resserrent : équipe **et** projet, plus l'un ou l'autre. Un lien choisi remplace en entier l'équipe de `mirador.json`. Retirer une clé garde les liens, pour le jour où elle revient.
- **Label par workspace** : facultatif. Sans label, un workspace relié prend toutes les issues de son équipe ou de son projet ; avec un label, seulement celles qui le portent, et un autre workspace sans label prend les autres. Le label ne filtre plus ce que Mirador lit.
- **Routage** : une issue lancée depuis Mirador reste dans ce workspace ; sinon le workspace relié à son projet, puis à son équipe, puis à tout son workspace Linear, puis les mots-clés du titre (ceux de la barre de commande). Un workspace relié à un autre workspace Linear ne prend rien de celui-ci. Une issue sans label, ouverte dans Linear intégré, suit aussi les liens. Plusieurs workspaces sur la même équipe ou le même projet : les mots-clés tranchent entre eux seuls. Rien de net : « Workspace à choisir », les trois plus probables en tête du menu.
- **Filtres et tri** : workspace Linear (s'il y en a plusieurs), équipe, projet, label (dont « Sans label ») et assignation (« Moi », « Sans assignation », les membres), plusieurs choix à la fois ; les options viennent des équipes, projets, labels et membres lus une fois par heure, pas des issues déjà chargées. Linear applique les filtres et le tri (`linear/filter.rs` écrit la requête) : changer un filtre relit les colonnes. Dans un filtre les choix s'ajoutent, d'un filtre à l'autre ils se resserrent. Tri : dernière modification, priorité, échéance, équipe. Les choix, gardés d'un lancement à l'autre, sont une préférence d'affichage de l'app (`UserDefaults`). Le nombre de la barre latérale ignore les filtres.
- **Colonnes** : une par état de Linear, comme dans Linear ; les états de même nom et de même catégorie se rejoignent d'une équipe et d'un workspace Linear à l'autre (« Todo » de deux équipes : une colonne). Ordre : triage, backlog, à faire, en cours, terminé, annulé, puis la position dans Linear. Une colonne n'apparaît que si une équipe affichée a cet état. Ce que Claude fait d'une issue (session liée, « Session attendue », PR à relire) se lit sur sa carte, plus dans sa colonne.
- **Lancer avec Claude** : fenêtre Cursor devant (Accessibilité, comme « Lancer »), lien `cursor://` avec la demande du cahier mot pour mot, non envoyée (avec plusieurs workspaces Linear, l'adresse de l'issue en plus : deux peuvent avoir une « ELO-142 »). Ensuite l'issue passe à l'état « In Progress » de son équipe (à défaut, le premier état « started » qui n'est pas une revue), seulement si elle n'avait pas commencé : une issue en revue ne recule pas. Si Linear refuse, Cursor s'ouvre quand même et la phrase affichée le dit. La demande garde « Pose-moi tes questions » : c'est le message d'Elouan à Claude, pas un texte de Mirador.
- **Lien à la session** : au `SessionStart` d'une session nouvelle (ni `resume` ni `compact`) dans le workspace du lancement, le plus ancien lancement en attente là-bas la prend. En secours, un `UserPromptSubmit` qui nomme l'issue (« ELO-142 ») la lie : utile quand la session se range dans un autre workspace (dossiers emboîtés). Table `linear_links` (migration 3). Relancer une issue recommence le lien.
- **Linear intégré** : troisième segment de la page (Tableau · Liste · Linear), une `WebView` SwiftUI de macOS 26 (WebKit) avec le magasin de données par défaut : la session Linear reste ouverte d'un lancement à l'autre. Sur une page d'issue (`linear.app/…/issue/ELO-142/…`), le cœur lit le workspace Linear et l'identifiant, et une barre « Lancer avec Claude » flotte en bas ; l'issue est lue dans Linear si elle n'est pas au tableau. Un lien cliqué vers un autre site (une PR) s'ouvre dans le navigateur ; les redirections de connexion restent dans la vue.
- **Barre latérale** : « Linear » sous « Vue d'ensemble », avec le nombre d'issues à lancer en `ink-3` (`.mi-side-num`), jamais en orange : rien n'y attend de réponse. **Liste** : une seule liste groupée, « À lancer » d'abord, comme le prototype.
- **Vérifié sans clé** : les requêtes GraphQL, variables comprises, validées contre le schéma public de Linear avec la bibliothèque `graphql` de référence ; une vraie requête HTTPS avec une fausse clé (`cargo test -p mirador-core -- --ignored live`) revient en « Clé Linear refusée ». Reste à essayer avec une vraie clé : lecture, routage, passage en In Progress, lien à la session, Linear intégré.

## Réglages en onglets

- **Huit onglets** : Général · Encoche · Workspaces · Cursor · Intégrations · Clés API · Choix du projet · Règles. Barre en haut de la page, symbole au-dessus du nom comme les réglages d'une app Mac, habillée comme le contrôle segmenté de la charte (piste `control-fill`, onglet choisi sur `card` + `shadow-card`, son symbole en accent). Fenêtre trop étroite pour les huit noms : seul l'onglet choisi garde le sien, les autres leur symbole (nom au survol). Le dernier onglet est retenu. Titre, recherche et onglets restent en place ; les listes défilent dessous.
- **Rangement** : Général en deux listes, « Apparence » (apparence, couleur du signal, style du bouton Autoriser) et « Accès » (Dock, barre des menus, ouverture à la connexion, raccourci global). Workspaces : « Affichés » puis « Masqués », toujours montrée (« Aucun workspace masqué. »). Cursor : l'ancienne section « Fenêtres de Cursor ». Règles : « Toujours autorisé ».
- **Recherche (⌘F)** : capsule comme la barre de commande, à droite du titre. Chaque mot saisi doit commencer un mot du réglage, casse et accents ignorés : nom, mots-clés, onglet ; la ligne d'explication seulement pour les mots de quatre lettres ou plus (« son » ne trouve pas « … de son workspace »). Résultats rangés par onglet ; ↑ ↓ choisissent, ↩ ouvre, Échap efface. Ouvrir un résultat change d'onglet, fait défiler jusqu'à la ligne et l'éclaire en `run-soft` 1,6 s (une liste entière : halo `run-soft` autour, comme celui d'une carte qui attend). Rien : « Aucun réglage ne correspond. ». Le registre (onglet, nom, ligne, mots-clés) tient dans `Window/Settings/SettingsIndex.swift` et les lignes de la page y lisent leurs mots ; clés et étapes du choix du projet y prennent ceux du cœur. Il reste côté Swift, comme tous les mots des réglages Mac : à passer dans le cœur le jour où l'app Windows/Linux voudra la même recherche.
- **Clés API** : une ligne par clé du cœur (Linear, Anthropic, TypeSafe) : nom, usage, état, « Créer une clé ↗ » vers la page du service, champ sécurisé et « Enregistrer » (clé vérifiée par le cœur hors du fil principal, erreur sous la ligne, champ vidé une fois enregistrée), « Retirer » après confirmation. Aide : les clés restent dans le trousseau, jamais dans un fichier. La clé Linear quitte Intégrations ; Intégrations garde la connexion Linear (état, erreur de lecture) avec « Gérer la clé » ou « Enregistrer une clé », qui ouvre Clés API sur la ligne éclairée, comme « Ouvrir les réglages » de la page Linear.
- **Choix du projet** : les cinq étapes du cœur dans l'ordre de la cascade, numérotées, chacune avec son interrupteur et son détail. Mots-clés : interrupteur allumé et grisé. Étape indisponible : interrupteur grisé, et « Enregistrer la clé » quand sa clé manque (Jev → TypeSafe, Claude Haiku → Anthropic). Une ligne d'aide : la demande et la liste des workspaces ne quittent le Mac que vers les services activés. L'ancien « Modèle de secours » n'est plus montré. `PickerStepView` n'a pas d'identifiant d'étape : l'app suit l'ordre du cœur (mots-clés, Apple, Jev, Haiku, Ollama).

- **Règles, des centaines** : ~520 règles « Toujours autorisé » sur le Mac de développement (223 pour tous les projets). Un bloc replié par fichier, avec son nombre ; un bloc ouvert dessine ses lignes à la demande, 60 d'abord puis « Afficher les N autres » ; « Filtrer les règles » ouvre les blocs sur ce qui correspond. Les fichiers sont lus hors du fil principal ; une règle retirée disparaît tout de suite (confirmation et `.bak` comme avant). Clic droit : « Copier la règle ».

## Chat ⌘K

- **Une conversation = une session Claude Code.** Le chat montre ce que le cœur lit dans la transcription (`conversations`, `conversation_messages`, `usage`). Mirador n'appelle aucun modèle pour répondre : un message part dans Cursor, jamais ailleurs.
- **Une seule porte.** Le champ « Que doit faire Claude ? » de la barre d'outils, ⌘K (ouvre ou ferme) et le raccourci global ouvrent le chat ; « Nouvelle session » sur la page d'un workspace l'ouvre sur une nouvelle conversation dans ce workspace. L'ancien panneau déroulant disparaît : ses pastilles de projet et « Lancer dans Cursor » passent sous la zone de saisie. Le champ de la barre d'outils ne se saisit plus, il affiche le brouillon.
- **Panneau** : environ 880 × 640 (un peu plus dans une grande fenêtre, moins dans une petite), sous la barre d'outils, `overlay` + `shadow-overlay`. Le contenu de la fenêtre est assombri derrière (noir à 14 % en clair, 32 % en sombre : la charte n'a pas de token pour ça). Échap, ✕ ou un clic à côté le ferme ; les brouillons restent. Pendant une composition (méthode de saisie), Échap reste à la méthode de saisie.
- **Colonne de gauche** : « Nouvelle conversation » (⌘N), la demande lancée qui attend sa session, puis les conversations récentes (forme de l'état, titre, heure du cœur, workspace, dernier message). Sélection en `run-soft`.
- **Usage en bas de la colonne de gauche**, et non dans l'en-tête comme prévu : à 880 px, le titre, « Ouvrir dans Cursor » et deux jauges avec leur phrase ne tiennent pas sur une ligne. Jauge en `run` (c'est le système, pas le tour de l'utilisateur). Rien quand le cœur ne sait pas.
- **Fil** : les demandes à droite sur `run-soft`, les réponses de Claude à gauche en carte, sur `paper`. Markdown : paragraphes et listes avec leurs styles en ligne, `code` en SF Mono sur `sunken`, titres en semi-gras, blocs de code et tableaux en bloc mono sur `sunken` (le découpage en blocs se fait en Swift : c'est du rendu). Les outils en lignes grises compactes (« Bash · npm test »), le détail au survol et au clic ; au-delà de 4 outils d'affilée, les 3 derniers et « + N ». Le fil reste en bas quand un message arrive, sauf si l'utilisateur est remonté lire.
- **Lecture** : toutes les 2 s tant que le chat est ouvert, et à chaque changement annoncé par le cœur, hors du fil principal ; les 200 derniers messages ; l'usage toutes les 30 s.
- **Saisie** : ↩ envoie, ⇧↩ (ou ⌥↩) ajoute une ligne, le ↩ d'une méthode de saisie ne fait que valider sa composition. Pas de guillemets ni de tirets typographiques automatiques : les demandes contiennent souvent du code.
- **Nouvelle conversation** : ↩ fait le lancement d'avant (fenêtre Cursor devant, demande pré-remplie, jamais envoyée). « Autre projet » ouvre un menu de tous les workspaces, en plus des trois suggestions. Le chat montre ensuite la demande « pré-remplie dans Cursor » jusqu'à l'arrivée de sa session, puis passe dessus. Si Cursor ne s'ouvre pas, la demande revient dans la zone de saisie.
- **Rattacher la session lancée** : en attendant que le cœur relie un lancement à sa session (comme il le fait pour Linear), l'app prend la première conversation apparue depuis le lancement dans ce workspace, ou dont le titre commence comme la demande ; elle abandonne au bout de 30 min. À passer dans le cœur.
- **Conversation ouverte dans Cursor** : avec « Message de suivi depuis Mirador » activé, ↩ passe par `FollowUpSender` (mêmes garde-fous, rien sans ↩ ou clic), et le résultat s'affiche sous la zone de saisie. Réglage coupé : « L'envoi dans une session ouverte passe par Réglages › Cursor › Message de suivi depuis Mirador. », avec « Réglages » (l'onglet Cursor, la ligne en surbrillance) et « Ouvrir dans Cursor ».
- **Session du terminal** : fil en lecture seule, sans « Ouvrir dans Cursor » ; une ligne le dit.
- **Vérifié** : aperçus en clair et en sombre (nouvelle conversation, fil avec outils et usage, message de suivi coupé, terminal sans message, demande lancée, aucune conversation), et la vraie fenêtre hors écran avec des données d'exemple (focus dans la saisie à l'ouverture, brouillon, projet suggéré, saisie qui grandit avec ses lignes, ↩ qui lance). **Pas encore vérifié** : la lecture des vraies transcriptions par le chat, l'envoi d'un message de suivi depuis le chat (jamais essayé sur les fenêtres Cursor d'Elouan), ⇧↩ et Échap au vrai clavier.

## Choix du projet : Jev et Haiku, clés API

Demande d'Elouan : utiliser Jev et Claude Haiku pour le choix du projet, et un seul endroit pour les clés API.

- **Cascade, dans le cœur** (`core/src/picker/cascade.rs`, donc aussi pour Windows et Linux) : mots-clés, puis chaque étape activée dans Réglages › Choix du projet, dans cet ordre : modèle d'Apple (Mac seulement, lancé par l'app qui passe sa réponse à `pick_project`), Jev, Claude Haiku, Ollama. Arrêt à la première réponse sûre, sinon trois pastilles : choix des modèles dans l'ordre de la cascade, puis le classement de Jev (au-dessus de 5 %), puis les mots-clés.
- **Réponse sûre** : mots-clés nets (règle d'avant) ; Jev, selon la probabilité de son choix, calibrée : 0,8 seul (`jev::MIN_PROBABILITY`, un mauvais projet au plus une fois sur cinq ; une présélection fausse se voit et se corrige, mais ↩ la lance aussitôt), 0,5 quand les mots-clés ou le modèle d'Apple désignent le même workspace (deux signaux indépendants d'accord, sur une quarantaine de workspaces) ; modèle d'Apple, Haiku, Ollama : seulement d'accord avec la piste des mots-clés (le meilleur score, même faible) ou avec une étape précédente, leur confiance propre ne valant rien (vérification 6).
- **Jev** (`core/src/picker/jev.rs`) : une question Choice sur les identifiants `w<id>` des 40 workspaces les plus récents, plus `none`. L'état est un objet nommé : `request`, `workspaces` (id, nom, client, mots-clés, description, noms des dossiers, jours depuis la dernière ouverture), `past_choices` (les 20 dernières corrections, en exemples, comme le permet la doc « State »). Les critères donnent nom et client. Alias `jev-latest` : les seuils ne sont pas réglés sur une version (pas encore de données). 2 s au plus.
- **Haiku** (`core/src/picker/haiku.rs`) : avec une clé Anthropic, l'API Messages (`claude-haiku-5-5`, version `2026-10-21`), la même invite que les autres modèles, une sortie JSON contrainte `{reason, workspace}` où `workspace` est un identifiant de la liste ou `none`, effort `low`, aucun paramètre d'échantillonnage. 6 s au plus. Sans clé : `claude -p --model haiku` comme avant, 12 s au plus (Claude Code démarre d'abord), seule exception prévue à « Mirador ne fait jamais travailler Claude ».
- **Échecs** : sans clé, clé refusée, délai, service saturé, réponse illisible : l'étape est sautée sans bruit, la suivante répond. Réglages › Choix du projet le dit (« Jev indisponible : clé refusée. ») ; une clé refusée en usage s'affiche aussi dans Clés API.
- **Frappe** : un appel plus récent arrête le précédent avant sa prochaine étape réseau ; les 16 derniers résultats complets (sans échec) sont gardés 10 min, tant que texte, réglages, workspaces, corrections et clés ne changent pas.
- **Réglages** : quatre interrupteurs, `picker_apple` (non), `picker_jev` (oui), `picker_haiku` (oui), `picker_ollama` (non). Le modèle d'Apple passe à non par défaut : Elouan veut Jev et Haiku. Lecture des réglages d'avant : « Ollama » donne Ollama seul (Haiku coupé : rien ne part chez Anthropic), « Claude Haiku » garde Haiku, « Aucun » (l'ancien défaut) prend les nouveaux défauts. `fallback_picker` reste, reflet des interrupteurs ; une interface qui ne connaît que lui (l'app Windows et Linux, une ancienne app Mac) le change, et les interrupteurs suivent. `mirador settings` affiche « Choix du projet : mots-clés, puis Jev (TypeSafe), Claude Haiku ».
- **Clés API** (`core/src/api_keys.rs`, `core/src/secrets.rs`) : Linear, Anthropic, TypeSafe dans le trousseau, service « Mirador », comptes `linear`, `anthropic`, `typesafe`. Le module du trousseau de Linear devient le module commun ; Linear garde son service (clé vérifiée par `viewer`), les fonctions `save_linear_key` et suivantes restent. Anthropic et TypeSafe : clé vérifiée par la liste des modèles (aucun token dépensé), refusée = pas gardée ; lue une fois au démarrage dans un fil à part, jamais sur celui de l'interface. Jamais dans SQLite, un fichier ou un journal.
- **Ce qui sort de la machine** : la demande et la liste des workspaces (noms, clients, mots-clés, descriptions, noms des dossiers, jamais leurs chemins) partent seulement vers les étapes activées, et pour Jev et l'API Haiku seulement avec une clé enregistrée. Haiku sans clé passe par le Claude Code de l'utilisateur, sur son abonnement : le texte de Réglages le dit. Mots-clés, modèle d'Apple et Ollama restent sur la machine.
- **Pont** : `ffi/src/keys.rs` (`api_keys`, `save_api_key`, `remove_api_key`, `picker_steps`, `pick_project`, `set_apple_model_available`). L'app Mac lance le modèle d'Apple s'il est activé, puis `pick_project` hors du fil principal ; l'app Windows et Linux appelle `pick_project`. `pick_with_fallback` et `settle_project` restent pour les anciens appels.
- **Vérifié sans clé** : corps et réponses de Jev et de l'API Messages sur des exemples de la doc, décisions de la cascade (sûre, incertaine, échecs), migration des réglages ; une vraie requête avec une fausse clé (`cargo test -p mirador-core -- --ignored live_providers`) revient en « Clé refusée » chez Anthropic et chez TypeSafe. Reste à essayer avec de vraies clés : `TYPESAFE_API_KEY=… cargo test -p mirador-core -- --ignored live_jev`, `ANTHROPIC_API_KEY=… cargo test -p mirador-core -- --ignored live_haiku`, puis la barre de commande.

## Sessions lues dans les transcripts, chat et usage

**Sessions vues sans hooks** (choix d'Elouan : « Oui, en lisant les transcripts »). Une session lancée avant « Connecter Claude Code », ou sans Mirador connecté, apparaît quand même.

- **Source** : `~/.claude/projects/<dossier>/<session>.jsonl` (ou `$CLAUDE_CONFIG_DIR/projects`), en lecture seule (`core/src/transcript/`). Le nom du fichier donne l'identifiant de la session, le même que celui des hooks. Les fichiers des sous-agents (`<session>/subagents/…`) ne sont pas lus.
- **Coût** : au lancement puis toutes les 10 s, dans un fil du serveur. Liste des dossiers et `stat` des fichiers modifiés depuis 7 jours ; un fichier n'est relu que si sa taille ou sa date change, et seulement son début (2 Mo au plus : dossier, première demande, point d'entrée) et sa fin (4 Mo au plus : dernière entrée, dernière réponse de Claude). Mesuré sur ce Mac : 21 transcripts de la semaine, 862 Mo en tout (le plus gros fait 236 Mo) ; premier passage en 9 ms, passage sans changement en 1 ms (`cargo test -p mirador-core --release --test live_transcripts -- --ignored --nocapture`). L'app n'est prévenue que si une session affichée change.
- **Lecture tolérante** : le format est interne à Claude Code et change d'une version à l'autre. Chaque ligne est lue seule, un champ d'un type inattendu vaut absent, une ligne inconnue est sautée, rien n'échoue.
  - Demandes : lignes `user` tapées par l'utilisateur. Écartés : résultats d'outils, `isMeta`, résumés de compaction, `origin.kind` autre que `human`, `promptSource: system`, commandes `/…` et leur sortie, notifications de tâches. Les balises de contexte de l'éditeur (`<ide_opened_file>`, `<ide_selection>`, `<system-reminder>`) sont retirées.
  - Réponses : lignes `assistant` (texte, appels d'outils, `stop_reason`). Les réflexions ne sont pas lues.
- **Laissées de côté** : les sessions dans un dossier temporaire (comme pour la détection) et celles lancées par un script (`entrypoint` en `sdk-…` : `claude -p`, Agent SDK, le choix du projet par Haiku).
- **État deviné** pour une session sans hook :
  - dernière entrée = réponse qui finit le tour (`end_turn`) : « À relire » pendant 2 h, puis « Au repos ». Cette règle passe avant la date du fichier : Claude Code écrit encore ses propres lignes après la réponse (titre, coûts…), et une session au repos depuis hier peut avoir un fichier modifié il y a 10 min ;
  - erreur d'API en dernier : « Erreur » pendant 2 h ;
  - tour pas fini (demande, appel d'outil, résultat d'outil) : « En cours » si le fichier a été écrit il y a moins de 30 s, ou si la dernière entrée a moins de 10 min (outil long, dialogue qui attend dans l'éditeur, longue réflexion) ; « Au repos » ensuite, Claude Code étant sans doute fermé ;
  - interrompue (« [Request interrupted by user] »), ou rien encore : « Au repos » ;
  - jamais « En attente » : sans hook, rien ne dit qu'un dialogue attend, et Mirador ne pourrait pas y répondre.
- **Dernière activité** : la date de la dernière entrée de la conversation, pas celle du fichier. **Fin** : jamais connue sans `SessionEnd` ; une session vue dans son transcript reste ouverte (`ended_at` vide) et compte pour la dernière ligne de la carte de son workspace.
- **Les hooks gardent la main** : colonne `source` (migration 4), `hook` ou `transcript`. Le premier événement de hook fait passer la session en `hook`, pour de bon : son état et ses demandes viennent alors des hooks. Pour une session des hooks, le transcript ne fait que compléter le titre, le point d'entrée et le chemin du transcript s'ils manquent, et avancer la dernière activité.
- **Titre** : la première demande, comme avec les hooks. Les transcripts portent aussi `ai-title` et `custom-title`, non utilisés. **Résumé** : la dernière réponse, avec les règles de `Stop`.
- **Pas connecté** : la phrase devient « Claude Code n'est pas connecté : Mirador lit les sessions dans leurs transcripts, sans les demandes ni l'usage du forfait. ».

**Chat (⌘K)** (`core/src/conversation.rs`, `ffi/src/conversation.rs`)

- `conversations()` : les sessions des 7 derniers jours, celles des hooks et celles des transcripts, la plus récente d'abord. `title` : la première demande, ou « Session sans titre ». `last_message` : la dernière demande ou réponse, première ligne utile sans marques Markdown ; à défaut, le résumé.
- `conversation_messages(session, limit)` : lu depuis la fin du transcript, en remontant jusqu'à `limit` messages (32 Mo lus au plus par appel). Gardé ensuite par fichier (8 fichiers, 2 000 messages) : l'appel suivant ne décode que ce que Claude Code a ajouté, et une ligne pas encore terminée attend l'appel suivant. Mesuré : les 100 derniers messages du transcript de 236 Mo en 46 ms, puis en 0,05 ms.
- **Messages** : demandes et textes de Claude en Markdown tel quel (8 000 et 20 000 caractères au plus). Chaque outil tient en une ligne, le détail à part (2 000 caractères au plus) : « Bash · npm test », « Lecture · src/main.rs », « Modification · … », « Écriture · … », « Recherche · motif », « Recherche de fichiers · motif », « Page web · adresse », « Recherche web · requête », « Sous-agent · description », « Liste de tâches », « Question · … », « Plan prêt », « outil (serveur) » pour un outil MCP. Les chemins sont relatifs au dossier de la session. Réflexions, résultats d'outils et sous-agents ne sont pas montrés.
- **Identifiant** d'un message : `uuid` de la ligne et rang du bloc, stable d'une lecture à l'autre.

**Usage du forfait** (`core/src/usage.rs`, `hook/src/status_line.rs`)

- **Voie documentée seulement** : la ligne d'état reçoit `rate_limits` (voir `verifications.md`). Lire le jeton OAuth du trousseau pour interroger Anthropic est interdit par les conditions d'Anthropic : Mirador ne le fait jamais.
- **« Connecter Claude Code » pose aussi `statusLine`**, avec le même accord et la même copie `.bak` : la commande `mirador-hook statusline`.
  - Une ligne d'état déjà présente est gardée dans la commande de Mirador (`--previous`, l'entrée entière en JSON écrit en hexadécimal, que le shell passe tel quel). Ses autres champs (`padding`, `refreshInterval`…) restent en place.
  - « Déconnecter » la remet exactement. Reconnecter (nouveau chemin de `mirador-hook`) garde la première.
  - Sur ce Mac, aucune ligne d'état avant.
- **`mirador-hook statusline`** : lit le JSON, envoie `rate_limits` seul à Mirador (message `status_line`, sans réponse ; rien quand Mirador est fermé). Il affiche ensuite la ligne d'état d'avant, lancée avec la même entrée et sa sortie telle quelle ; sans ligne d'avant, « 5 h 42 % · semaine 18 % », ou rien. Il ne reste jamais plus de 30 s.
- **Dans Mirador** : le dernier relevé est gardé (réglage `usage_rate_limits`, avec son heure d'arrivée). Une fenêtre dont l'heure de reprise est passée est retirée.
  - `usage()` : « 5 heures » et « Semaine », « 42 % · reprise à 16:00 », « reprise demain 01:00 », « 18 % · reprise jeudi 09:00 », en heure locale. `resets_at` en millisecondes, comme les autres dates du pont.
  - `None` sans relevé, ou quand toutes les fenêtres ont repris.
  - L'app n'est prévenue que si les limites changent ; la date du relevé avance au plus une fois par minute.
  - `mirador usage` l'affiche en ligne de commande.
- **Statut de l'intégration** : « connecté » seulement si les hooks et la ligne d'état sont ceux de ce `mirador-hook`. Une connexion d'avant, hooks seuls, devient « La ligne d'état de Mirador manque ou vise un autre mirador-hook : Claude Code est à reconnecter pour relever l'usage du forfait. ». `claude_usage_label` donne « Usage du forfait : relevé par la ligne d'état. » (ajouté à part, pour ne pas changer `IntegrationStatus` côté Swift).
- **Extension de Cursor** : elle ne semble pas lancer la ligne d'état (voir `verifications.md`). L'usage n'arrivera sans doute que des sessions du terminal.
- **Accord de « Connecter »** : la phrase cite les hooks et la ligne d'état ; Intégrations affiche d'où vient l'usage du forfait (`claude_usage_label`).
- **Titres** : les blocs qu'un outil met devant la demande (`<browser_instruction>…</browser_instruction>` de Claude in Chrome, souvent un bloc de texte à part) sont retirés avant d'en faire le titre, pour les hooks comme pour les transcripts ; une demande qui n'est qu'un bloc reste telle quelle. Migration 5 : les titres commençant par « < » sont relus.
- **Modèle et effort** : lus dans le transcript (`message.model` des réponses du fil principal, champ `effort` des lignes), la dernière valeur l'emporte ; en-tête du chat « Opus 5.5 · effort très élevé ». Le lien de l'extension (`/open`) ne prend que `prompt` et `session` : Mirador ne peut pas choisir le modèle ni l'effort d'une nouvelle session, ils se choisissent dans Cursor.
- **Quotas absents** : le chat dit pourquoi, dans les mots du cœur (`usage_missing_label`), avec un lien vers Réglages › Intégrations. Aucune autre source locale des quotas (ni transcripts, ni journaux de Cursor, ni caches de Claude Code) ; le jeton OAuth du trousseau reste exclu.
- **« En cours » à l'accent** : en gris neutre, une session qui tourne ne se distinguait pas d'une au repos (retour d'Elouan). Pastille et anneau passent à `run` / `run-soft` ; sur une ligne sélectionnée de la barre latérale (fond accent), l'anneau passe en `on-run`. Charte mise à jour.
- **Aperçu du signal** : Réglages › Général montre la pastille « En attente », le compteur et le bouton Autoriser avec la couleur et le style choisis ; le signal ne se voit sinon que quand une demande attend. Le bleu reste l'accent du Mac.
- **Signature** : `bundle.sh` signe ad hoc avec une exigence désignée `identifier "app.mirador.Mirador"` au lieu du hachage de la fabrication, pour que macOS garde l'enregistrement de l'écran et l'Accessibilité d'une fabrication à l'autre (une autorisation donnée à une fabrication précédente restait cochée mais refusée).
- **Certificat Apple Development** (7 décembre 2026) : Elouan a créé un certificat gratuit (Apple ID, « Personal Team », sans le programme à 99 $). Il manquait l'autorité intermédiaire Apple WWDR G3 dans le trousseau (seule l'ancienne, expirée en 2023, y était) : ajoutée après vérification de sa chaîne jusqu'à l'Apple Root CA. `bundle.sh` signe désormais avec ce certificat ; le trousseau et les autorisations reconnaissent l'app par l'équipe, plus par l'empreinte de chaque fabrication.
- **Filtres de la vue d'ensemble** : état (Tous, En cours, À relire, Au repos, Erreur, avec leur nombre ; un état absent n'a pas de bouton), client (menu), texte (nom, client, dossiers ; casse et accents ignorés). État et client gardés d'un lancement à l'autre, pas le texte. Filtrage en Swift, comme la recherche des réglages : à passer dans le cœur si l'app Windows/Linux en veut.
- **`mirador pick "<demande>"`** : le CLI demande à l'app lancée (socket, `PickProject`) de faire tourner son choix du projet avec ses clés et ses réglages, et affiche ce que chaque étape a répondu. Rien n'est lancé ; Apple à part (il tourne en Swift). Sert à essayer Jev et Haiku sans l'interface.

## Tags de workspace

- **Pourquoi** : Elouan n'a pas le même usage en freelance, chez lui ou sur ses projets perso ; épingler et masquer ne suffisent pas. Les tags sont les siens, rien n'est deviné.
- **Cœur** : colonne `workspaces.tags` (liste JSON, migration 6), nettoyée par `tags::normalize` (espaces, une seule graphie à la casse et aux accents près, 32 caractères, 8 tags au plus). Poser un tag valide le workspace, comme épingler ; la détection n'y touche pas. `workspace_tags()` compte les tags des workspaces non masqués. CLI : `mirador workspaces tag <n°> <tag>…` (sans tag : les retire).
- **App** : clic droit › Tags (cocher, « Gérer les tags… »), ligne de tags sous le titre de la page du workspace (« × » pour retirer), puces sur les cartes. Un seul filtre par tag, partagé par la vue d'ensemble et la barre latérale et gardé d'un lancement à l'autre ; ce qui attend une réponse reste toujours affiché.
- **Sélecteur en bulle** (10 décembre, Mac et Tauri) : « Gérer les tags… » et « Ajouter un tag » ouvrent un champ qui cherche et crée à la fois, à la place de la boîte de dialogue « Nouveau tag ». Cocher agit tout de suite, sans bouton de validation. « Créer » n'apparaît que si aucun tag n'a déjà ce nom, à la casse et aux accents près.
- **Réglages › Workspaces › Tags** (10 décembre) : chaque tag avec les workspaces qui le portent, pour l'ajouter, le retirer, le renommer ou le supprimer partout, workspaces masqués compris. Renommer vers un tag qui existe déjà fusionne les deux. Seule la suppression demande une confirmation. Un tag n'existe que porté par un workspace : il n'y a pas de table des tags, et retiré du dernier, il disparaît.
- **Linear intégré, navigation** : une barre au-dessus de la vue (précédent, suivant, recharger, adresse, « Ouvrir dans le navigateur », menu « Accueil de Linear » et « Effacer la connexion… »). Après un mauvais compte Google, « Effacer la connexion » vide les données web de Mirador (seule la vue Linear s'en sert) et revient à la page de connexion. Se connecter dans le navigateur ne connecte pas la vue : les cookies ne sont pas partagés.


## Quotas demandés à Claude Code

- **Problème** : la ligne d'état reçoit les quotas, mais elle ne tourne que dans le terminal. L'extension de Cursor reçoit aussi les quotas à chaque réponse (`rate_limit_event`), mais elle les passe à son panneau sans les écrire nulle part. `cachedUsageUtilization` dans `~/.claude.json` n'est rafraîchi que par `/usage` : la copie trouvée datait de six jours.
- **Solution** (`core/src/usage_probe.rs`) : Mirador lance Claude Code sans message et lui envoie la requête de contrôle `get_usage`, celle de `/usage`. Il lit la réponse, puis Claude Code s'arrête. L'appel prend environ 2 s.
  - Arguments : `claude -p --input-format stream-json --output-format stream-json --verbose --no-session-persistence --safe-mode --strict-mcp-config --settings {"disableAllHooks":true}`.
  - Aucun message n'est envoyé à Claude et aucun token n'est dépensé. Mirador ne lit pas le jeton du compte : Claude Code interroge Anthropic avec le sien.
  - Hooks coupés : aucune fausse session n'apparaît dans Mirador (vérifié). Rien n'est enregistré.
  - Ce n'est pas « faire travailler Claude » au sens de la règle du projet. Le réglage « Quotas demandés à Claude Code » (Intégrations) est actif par défaut et peut être coupé.
- **Rythme** : toutes les 2 min tant qu'une session travaille ou a travaillé dans les 15 dernières minutes, toutes les 20 min sinon. Pas de nouvelle demande quand un relevé plus récent existe déjà, par exemple celui de la ligne d'état d'une session du terminal.
- **Risque** : Claude Code marque `get_usage` comme expérimental. Une réponse illisible est écartée, et l'erreur s'affiche dans le chat et dans Intégrations.

## Tokens par session

- **Lecture** (`core/src/transcript/tokens.rs`) : le `usage` de chaque réponse de Claude, tiré des transcripts. Une réponse s'étale sur plusieurs lignes qui portent le même `message.id` ; elle ne compte qu'une fois, sa dernière ligne l'emporte. Les fichiers des sous-agents (`<session>/subagents/`) s'ajoutent au total.
- **Contexte** : ce que la dernière réponse de la conversation principale a lu (entrée, lecture du cache, écriture du cache). Il baisse après une compaction.
- **Coût mesuré sur ce Mac** : 16 transcripts et 69 fichiers de sous-agents sur 7 jours, soit 1 Go. La première lecture prend 1,06 s ; ensuite, seul ce qui s'ajoute est lu, en moins de 1 ms toutes les 3 s.
- **Affichage** : « 1,2 M tokens · contexte 84 k » sous la session (page du workspace) et dans l'en-tête du chat. Le détail apparaît au survol : cache lu, cache écrit, tokens produits, tokens envoyés, nombre de réponses. Le cache lu domine : une longue session dépasse le milliard de tokens (« 1,8 Md »).

## Trousseau et signature

- **Cause des demandes répétées** : l'app est signée ad hoc. Pour le trousseau, son identité est alors l'empreinte du binaire (`cdhash:` dans la liste de partition des éléments). Chaque build en change, donc macOS redemande l'accès aux clés. Sur ce Mac, 7 empreintes avaient été autorisées une par une. L'exigence désignée par identifiant règle les autorisations TCC, mais pas le trousseau.
- **Correctif** : signer avec un certificat « Apple Development », gratuit avec un identifiant Apple dans Xcode, sans compte développeur payant. Le trousseau reconnaît alors l'équipe (`teamid:`), et chaque build sera accepté.
  - `bundle.sh` prend le premier certificat de ce type, ou `MIRADOR_SIGN_IDENTITY` s'il est défini. Sans certificat, il signe ad hoc et le dit.
  - Un certificat auto-signé n'aide pas : sans identifiant d'équipe, le trousseau retombe sur l'empreinte (vérifié).
- **Affichage** : quand macOS refuse de donner une clé, Réglages › Clés API indique « Clé dans le trousseau, accès refusé par macOS » avec « Réessayer », au lieu d'un champ vide qui faisait croire la clé perdue.

## Quotas : toutes les fenêtres du forfait

- **Fenêtres lues** : `get_usage` donne `five_hour` (Pro et Max), `seven_day`, et selon le forfait `seven_day_opus` et `seven_day_sonnet`. Mirador montre chacune quand elle existe : « 5 heures », « Semaine », « Semaine · Opus », « Semaine · Sonnet ».
- **Cas d'Ultra** : ce forfait n'a pas de fenêtre de 5 heures, d'où une seule fenêtre ici.
- **Ligne d'état** : celle du terminal ne donne que la fenêtre de 5 heures et la semaine.

## Équivalent API d'une conversation

- **Ce que c'est** : un clic sur « 1,2 M tokens · contexte 84 k » montre ce que les tokens coûteraient facturés par l'API d'Anthropic. Le détail est donné par modèle et par sorte de token : cache lu, cache écrit, produits, envoyés, recherches web. Un abonnement ne paie pas ce montant : c'est un repère.
- **Tarifs** (`core/src/pricing.rs`) : ceux de platform.claude.com/docs/en/about-claude/pricing, lus le 7 décembre 2026. La date du relevé s'affiche avec le chiffre.
- **Règles de prix**, appliquées réponse par réponse :
  - Écriture du cache : 1,25 fois le prix d'entrée pour la durée de 5 min, 2 fois pour 1 h. Claude Code utilise 1 h, et les transcripts donnent la répartition (`cache_creation.ephemeral_1h_input_tokens`).
  - Lecture du cache : prix propre à chaque modèle (Opus 5.5 : 0,20 $).
  - Haiku 5.5 est plus cher pour une requête de plus de 100 000 tokens.
  - Le mode rapide double les prix ; l'inférence limitée aux États-Unis ajoute 10 %.
  - Une recherche web coûte 0,01 $.
- **Modèle inconnu** de la table : « tarif inconnu », sans être compté dans le total.
- **Sur ce Mac** : la plus longue session (1,8 milliard de tokens, presque tout en cache relu) vaut environ 640 $.

## Plusieurs éditeurs

- **Registre** (`core/src/editors.rs`) :
  - **Famille VS Code** : Cursor, VS Code, VS Code Insiders, Windsurf, VSCodium, Kiro, Antigravity et Trae dans une table. Tout autre fork installé est trouvé par son `Contents/Resources/app/product.json` (nom, bundle, schéma du lien, commande, dossiers).
  - **IDE JetBrains et terminaux** (Terminal, iTerm, Ghostty, Warp, WezTerm, kitty, Alacritty) : reconnus comme apps hôtes d'une session.
  - **Sur ce Mac** : Cursor (avec l'extension Claude Code), Kiro et Antigravity.
- **L'extension** : son lien `<schéma>://anthropic.claude-code/open` fonctionne dans tout fork qui l'a installée. Elle ne regarde pas le schéma (lu dans son code).
- **App hôte d'une session** :
  - Le hook transmet `__CFBundleIdentifier`, `VSCODE_PID`, `VSCODE_IPC_HOOK`, `TERM_PROGRAM` et `TERMINAL_EMULATOR`. Rien de secret.
  - Le cœur tranche dans cet ordre : le dossier de l'éditeur dans `VSCODE_IPC_HOOK`, le programme de `VSCODE_PID`, le bundle, puis le terminal.
  - Le bundle passe après parce qu'un éditeur lancé depuis un terminal peut hériter du bundle de ce terminal.
  - `CLAUDE_CODE_ENTRYPOINT` ne distingue pas les forks : il vaut toujours `claude-vscode`.
  - Le résultat est rangé dans la table `session_hosts` (migration 7).
- **Où s'ouvre un workspace** : dans l'éditeur de sa dernière session tenue dans un éditeur, sinon dans l'éditeur par défaut. « Ouvrir » sur une session ramène son app ; pour un terminal, l'app revient au premier plan.
- **Où démarre une nouvelle session** : dans l'éditeur du workspace s'il accepte le lien de l'extension, sinon dans l'éditeur par défaut (`launch_editor_name`).
- **Titres de fenêtre** : Antigravity met le dossier en premier ; les règles en tiennent compte grâce à l'éditeur de chaque fenêtre.
- **Fenêtres suivies** (vignettes, mise au premier plan) : celles des éditeurs choisis. Sans choix, ce sont les éditeurs trouvés avec l'extension Claude Code, plus l'éditeur par défaut.
- **Premier lancement** : une fenêtre liste les éditeurs installés et coche ceux qui ont l'extension. Elle fait choisir l'éditeur des nouvelles sessions, puis propose « Terminer et connecter Claude Code ». « Passer » garde les réglages par défaut. Réglages › Éditeurs › « Relancer la configuration » la rouvre.
- **Windows et Linux** : l'app Tauri a les mêmes écrans. Elle trouve les éditeurs par leur dossier de configuration ; le `product.json` n'est lu que sur Mac pour l'instant.

## Demande validée dans l'éditeur

- **Constat** : une autorisation validée dans Cursor restait affichée dans Mirador jusqu'à la fin de la commande. La base le montre : demandes réglées 130 à 170 s après leur arrivée, à la seconde où le résultat de l'outil s'écrit.
- **Cause** (lue dans le code de Claude Code 2.1.337) : quand la réponse vient de l'éditeur, Claude Code n'arrête pas le hook `PermissionRequest`. Il le laisse tourner jusqu'à `PostToolUse`. Il ne l'interrompt que quand le tour est interrompu, ce qui arrive avec un refus. Aucun événement ne signale une acceptation, et rien ne s'écrit dans le transcript à ce moment-là. `PermissionDenied` ne concerne que les refus du mode automatique.
- **Solution** (`hook/src/editor_answer.rs`) : pendant son attente, un hook Bash regarde toutes les 0,7 s les processus enfants de Claude Code (`ps -A -ww -o ppid=,command=`). Une commande acceptée y démarre aussitôt : `/bin/zsh -c source … && eval '<commande>' …`. Dès qu'elle apparaît, le hook envoie `AnsweredInEditor` à Mirador, qui range la demande « réglée ailleurs », puis il s'arrête sans décision.
  - Le processus Claude Code est le parent du hook, ou son grand-parent quand le hook passe par un shell.
  - Vérifié sur les vrais processus : la commande d'arrière-plan de cette session est retrouvée sous Claude Code (pid 53519).
- **Les autres outils** (Edit, Write, WebFetch) finissent vite : `PostToolUse` suffit. Un refus dans l'éditeur interrompt le tour, ce qui coupe le hook, et Mirador le voit tout de suite.

## Couleur d'accent

- **Constat** : la couleur du signal ne colore que ce qui attend une réponse (encoche, « En attente », Autoriser). Tout le reste suivait le bleu du Mac : changer la couleur ne changeait presque rien tant que rien n'attendait.
- **Ajout** : « Couleur d'accent » (Réglages › Général). Par défaut, elle suit l'accent du Mac ; sinon, elle prend une teinte du nuancier. Elle colore les boutons principaux, « En cours », les interrupteurs, les cases, les liens, l'anneau de focus et les contrôles système (`.tint`).
  - Le cœur dérive ses variantes comme celles du signal (`derive_palette`) : fond, fond doux, texte sur le fond.
  - Côté Mac, `gen-colors.py` rend `run`, `run-soft`, `on-run` et `focus-ring` calculés.
  - L'app Tauri pose `--run`, `--run-soft` et `--on-run`.
- **Le signal garde son rôle** : ce qui attend une réponse ressort toujours, même avec un accent choisi.

## Performance : pas de boucle d'animation dans la fenêtre

- **Mesure** : Mirador prenait 52 à 73 % d'un cœur en continu, et Mission Control (F3) saccadait.
- **Cause** (profil `sample`) : le fil principal recalculait sans cesse la mise en page de la fenêtre, barre d'outils comprise. En cause, l'anneau « En cours » qui tournait (`repeatForever`, 4 s le tour) dans la barre latérale, les cartes et le compteur de la barre d'outils, et la pastille d'« En attente » qui pulsait à 30 images/s. Sur Mac, SwiftUI redessine alors toute la fenêtre à chaque image.
- **Correctif** : l'anneau « En cours » est immobile, et la pastille de la fenêtre aussi. Seule l'encoche, sa propre petite fenêtre, garde la pulsation quand une demande attend. La charte est mise à jour (`docs/charte/README.md`).
- **Après** : environ 1 % de CPU au repos (pic 6 %), 155 Mo de mémoire. Pour comparaison, au même moment, les cinq processus de rendu Electron de Cursor occupaient 1,9 Go.

## Chat : commandes, sorties et modifications

- **Source** : chaque résultat d'outil arrive dans une ligne plus loin dans le transcript que son appel, et désigne cet appel par `tool_use_id`. Claude Code y garde aussi `toolUseResult`, avec la sortie d'une commande (`stdout`, `stderr`) et le patch d'une modification (`structuredPatch` : des blocs de lignes `+`, `-` et ` `).
  - Mirador ne lit que ces champs : le fichier entier que garde une modification (`originalFile`) est sauté sans être chargé.
  - Le lecteur relie chaque résultat à son appel, quel que soit l'ordre de lecture (en avançant ou en remontant).
- **Affichage** : une modification montre « +N −M » sur sa ligne. Dépliée, la ligne montre la commande ou le chemin, puis le diff en couleurs (les 40 premières lignes, puis « Tout afficher »), ou la sortie (24 lignes, en rouge pour une erreur).
  - Sans patch gardé, le diff vient de l'appel lui-même (`old_string` et `new_string`, ou le contenu écrit).
  - Côté cœur, une sortie est coupée à 200 lignes et un diff à 400.
- **Chargement par tranches** : le chat lit les 60 derniers messages, puis 60 de plus chaque fois que le fil arrive en haut. Le message qui était en haut reste à sa place.
  - Mesuré sur une conversation de 56 Mo : le cœur lit 60 messages en 3,5 ms et 200 en 9 ms. La lenteur venait du dessin de 200 messages d'un coup, pas de la lecture.
- **Windows et Linux** : l'app Tauri n'a pas encore le chat ⌘K, qui reste à porter.

## Vignettes et Mission Control

- Les vignettes ne se rafraîchissent que quand Mirador est l'app active. Avec F3, la fenêtre de Mirador redevenait visible et la capture des fenêtres de l'éditeur reprenait pendant l'animation.

## Refonte visuelle : direction « tour de contrôle »

- **Méthode** : skill unslop (heydamir, CC BY 4.0). Audit de la fenêtre, direction en cinq lignes, puis maquettes sur un canevas avant de toucher au SwiftUI.
  - Canevas : https://claude.ai/artifact/Fo7SbTk3K7znYWxhMM3Pfv. Il contient 8 écrans : la fenêtre principale, la page d'un workspace, les conversations ⌘K, Linear, Réglages › Général, Réglages › Encoche, l'encoche et le premier lancement.
- **Direction** : Mirador montre ce que font les sessions Claude Code et ce qui attend une décision. Caractère vigilant, posé, précis. Univers d'une tour de contrôle la nuit.
- **Signature** : la bande, à la manière d'une fiche de vol. À gauche, un onglet d'état avec l'indicatif du workspace en mono (`VAL·TOURNÉES`). Le reste est découpé en cases chiffrées : modèle, contexte, tokens, coût API.
- **Deux temps forts** : la demande en attente, en bande orange, et la frise de la journée (l'activité par workspace ou par session, avec les décisions attendues).
- **Validé par Elouan** :
  - l'orange de la charte comme couleur par défaut, que l'on peut toujours changer dans les réglages ;
  - le verre aussi sur le contenu, qui donne de la profondeur (« Réduire la transparence » du Mac le remplace par des fonds pleins) ;
  - les vignettes en direct des fenêtres de l'éditeur, qui restent : sur la vue d'ensemble et en grand sur la page du workspace.
- **Une seule « Couleur »** (validé) : elle change à la fois le signal (ce qui attend une réponse) et l'accent (« En cours », sélection, interrupteurs, focus). Orange de la charte par défaut, 9 teintes. Les réglages « Couleur du signal » et « Couleur d'accent » fusionnent.
  - « En attente » et « En cours » ont alors la même couleur : la forme les distingue (carré plein ou anneau ouvert), et le mot aussi.
  - En clair, l'accent prend la version texte de la couleur (plus foncée), pour rester lisible sur fond blanc.
- **Maquettes ajoutées** : Linear (tableau et liste), Réglages › Encoche (aperçu selon le nombre de cartes) et le premier lancement (choix des éditeurs, puis ce que change « Connecter Claude Code »).

## Chat ⌘K : les mêmes possibilités que Claude Code

Mirador est une surcouche à Claude Code : son chat doit offrir les mêmes gestes que le panneau de l'éditeur (demandé par Elouan, maquette « Conversations ⌘K »).
- **Modèle et effort**, choisis depuis le champ de saisie.
- **`@`** pour mentionner un fichier du workspace, **`/`** pour les commandes : celles de Claude Code, celles de l'utilisateur et celles du projet.
- **Fichiers et images** à déposer sur le champ, ou à joindre avec le trombone.
- **« Liens et fichiers »** : un bouton de la conversation ouvre la liste de tous les liens et fichiers échangés, dans l'ordre d'envoi, avec qui les a envoyés (Moi ou Claude) et ce qui leur est arrivé (lu, modifié, créé). Filtre Tout, Fichiers ou Liens ; un clic ramène au message.
- **À étudier avant de coder** : le message de suivi passe aujourd'hui par la conversation ouverte dans l'éditeur. Il faut vérifier comment y faire passer le modèle, l'effort (`/model` et équivalents), les mentions et les fichiers joints. Une image déposée devra sans doute être copiée dans un dossier temporaire du projet, puis citée par son chemin. La liste des liens et fichiers se lit dans le transcript, côté cœur Rust.

## Refonte, étape 1 : fondations et « Aujourd'hui »

- **Surfaces** : nouveaux jetons dans la charte (`panel`, `panel-edge`, `glass-page`, `glass-panel`, `glass-panel-edge`, `glass-highlight`, `glass-sunken`, `grid`, `segment`, `segment-live`), repris des maquettes. `Palette.swift` est régénéré depuis `tokens.json`.
- **Réglage « Verre »** (Réglages › Général) : « Barres seulement » ou « Aussi le contenu », ce second choix par défaut. Avec le verre, la page laisse passer le bureau flouté par le système, et les panneaux sont translucides : filet clair, reflet d'un point en haut, ombre douce dessous. « Réduire la transparence » du Mac l'emporte. Le réglage est rangé dans le cœur (`glass_content`).
- **Bande** (`Strip`) : onglet de 160 pt avec l'indicatif et la nature de la demande, contenu, cases chiffrées à droite à partir de 760 pt de large. Les cases donnent le modèle (celui qui a coûté le plus dans la session), le contexte, les tokens et le coût API, avec les chiffres courts du cœur.
- **Indicatif** (cœur, `present::callsign`) : 3 lettres du client, puis le nom en 14 lettres au plus, coupé entre deux mots. Les petits mots sont retirés (« Gestion de flotte » → `GESTION-FLOTTE`).
- **Formats dans le cœur**, pour l'app Windows/Linux aussi : `duration_label` (« 1 h 25 »), `clock_label` (« 18:20 »), `day_label` (« lundi 7 décembre »), chiffres courts des tokens, pourcentage et reprise de l'usage du forfait.
- **« Aujourd'hui »** remplace « Vue d'ensemble ». Dans l'ordre :
  - les demandes en attente, en bandes ;
  - les sessions, en tableau ; les colonnes se retirent quand la fenêtre est étroite ;
  - les vignettes des fenêtres ouvertes ;
  - tous les workspaces, en liste compacte avec les filtres ;
  - « Non classé », en bandes.
  La barre d'outils porte le titre, la date, « Nouvelle tâche » (⌘ K) et les compteurs en chiffres simples. La barre latérale finit par « Forfait Claude » : 5 heures, semaine et heure de reprise.
- **Formes d'état** : carré plein pour « En attente », anneau ouvert pour « En cours », coche pour « À relire », tiret pour « Au repos », triangle pour « Erreur ». Les boutons ont des coins de 8 pt. Les liens « Ouvrir dans… » sont en encre discrète, la couleur restant réservée à ce qui attend et à ce qui tourne.
- **Vignettes des workspaces à plusieurs dépôts** (signalé par Elouan) : un workspace `.code-workspace` et un dossier parent du même nom (`atelier` et `Atelier`) recevaient la même note pour la fenêtre « … — atelier (Workspace) ». À égalité, la fenêtre n'allait à personne. Désormais le suffixe « (Workspace) » ou « (Espace de travail) » désigne le workspace qui a un fichier `.code-workspace`, et un dossier du même nom compte moins.
- **Pas encore fait** :
  - la frise de la journée (étape 2) : il faut d'abord que le cœur garde les segments d'activité, les attentes et les tokens par jour ;
  - les entrées « En attente » et « Sessions » de la barre latérale, qui doivent faire défiler la page jusqu'à leur section.

## Dictée et chat détachable (demandés pour plus tard)

- Étude complète dans `docs/etude-dictee-et-chat-detache.md`.
- **Dictée** :
  - Une clé Claude ne sert à rien, l'API ne prend pas l'audio.
  - La dictée de Claude Code passe par le compte claude.ai et n'a pas d'API publique : Mirador ne peut pas la reprendre sans lire le jeton OAuth, ce qui est interdit.
  - Le moteur d'Apple est écarté par Elouan : il écorche le français mêlé d'anglais et les mots du projet.
  - Piste retenue pour l'essai : un service en ligne avec une clé, appelé par le cœur Rust (donc aussi sous Windows et Linux), nourri du vocabulaire du workspace. ElevenLabs Scribe en tête pour la qualité, OpenAI le plus discret sur les données. Sans clé : Whisper en local.
  - Avant de coder : un essai à l'aveugle sur une vingtaine de phrases d'Elouan.
  - À décider par Elouan : le service, la relecture par Claude Haiku (ce serait une nouvelle exception à « Mirador ne fait jamais travailler Claude »), l'envoi des noms de fichiers des projets clients, Whisper sans clé, le geste du micro.
  - Un texte dicté n'est jamais envoyé tout seul.
- **Chat détachable** : une fenêtre `NSPanel` qui partage l'état du chat, avec « Toujours au premier plan » et sa position gardée. Il ne doit jamais y avoir deux chats ouverts à la fois. Fait le 15 décembre : voir « Fenêtres détachables sur Mac ».

## Dépôt public

- Remote `origin` : https://github.com/elouanb7/mirador. Rien n'a encore été poussé.
- Avant chaque commit, on vérifie qu'aucun secret ne part (demande d'Elouan).
- Premier contrôle :
  - aucune vraie clé, seulement des clés factices dans les tests ;
  - le `.gitignore` couvre maintenant `.env`, les bases, les `*.bak`, les fichiers de signature et `settings.local.json` à tout niveau ;
  - des noms de clients qui semblent réels restent dans la charte, les tests du cœur et ce fichier : il faut décider s'ils restent avant de publier.

## Questions de Claude, vignettes et barre latérale (retours du 7 décembre)

- **Réponses détaillées** : chaque réponse d'une question montre sa description sous son titre, comme dans Claude Code. Quand des réponses ont un aperçu (maquette ASCII, extrait de code), il s'affiche en mono à droite, celui de la réponse survolée. L'aperçu de la réponse choisie repart vers Claude dans `annotations`, comme le fait Claude Code.
- **« Autre réponse »** : une dernière ligne devient un champ au clic. ↩ envoie le texte comme réponse ; à plusieurs choix, il s'ajoute aux réponses cochées.
- **« Contexte »** : un bouton discret dans l'en-tête de la bande ouvre ce que Claude a écrit juste avant la demande (ses textes depuis le dernier message de l'utilisateur, sans les outils). Le cœur le lit dans la transcription (`request_context`) ; au-delà d'une douzaine de lignes, la boîte défile, calée sur la fin.
- **Question commencée dans l'éditeur** : Mirador ne peut pas reprendre à l'étape 3 sur 4. Claude Code ne transmet les réponses qu'une fois toutes données, et une réponse de Mirador remplace tout le questionnaire. Proposé : des onglets pour aller à n'importe quelle question et refaire vite les premières (à valider).
- **Vignettes** : toutes dans un cadre 16:10, la fenêtre calée par le haut. Avant, chaque vignette prenait les proportions de sa fenêtre et les légendes d'une rangée n'étaient pas alignées.
- **Barre latérale** : remplacé le même jour par l'ordre des messages de l'utilisateur (section suivante).
- **Pagination, clic sur une session, voile derrière le chat** : faits (section suivante).

## Ordre des listes, relecture et refonte fusionnée (7 décembre, suite)

- **Ordre des listes** (demande d'Elouan) : sessions, conversations, vignettes et workspaces de la barre latérale suivent l'heure du dernier message de l'utilisateur, pas l'activité de Claude, qui écrit sans arrêt et faisait tout bouger. Seul ce qui attend (autorisation, question) remonte en tête. Puis le nom. Le cœur garde `last_prompt_at` par session (hook `UserPromptSubmit`, ou dernier message trouvé dans la transcription) et donne l'ordre (`present::session_order`, `sidebar_order`) : Windows et Linux rangent pareil.
- **« À relire » → « Au repos »** : dès que la session est ouverte depuis Mirador (éditeur, conversation dans le chat), sinon au bout de 24 h. Une session mise au repos le reste tant que rien de nouveau ne s'y passe.
- **Raccourcis** : une seule touche dessinée par raccourci, « ⌘K », comme dans les menus de macOS. Deux carrés « ⌘ » « K » se lisaient comme deux touches l'une après l'autre.
- **Encoche** : 560 pt de large. Les questions y ont aussi la description des réponses, l'aperçu de celle survolée (sous la liste, faute de place), « Autre réponse » et « Contexte ».
- **Aujourd'hui** : pagination par le cœur (`paging`) ; 4 demandes, 10 sessions, 12 workspaces, 6 sessions non classées par page. Un clic sur une session ouvre sa conversation dans le chat ; l'indicatif, son workspace.
- **Journée** : la frise vient des horodatages des transcriptions, gardés 48 h par minute.
- **Réglages** : navigation à gauche, contenu centré, 960 pt au plus.
- **Linear** : un workspace choisi à la main l'emporte sur la route de l'équipe.
- **Chat ⌘K** :
  - Voile sur la fenêtre (assombri et légèrement flouté, seulement assombri avec « Réduire la transparence ») ; un clic dessus ferme.
  - Modèle et effort affichés, pas modifiables : le lien qui ouvre Cursor ne porte que le message et la session, et `/model` dans l'extension change le défaut de toutes les sessions.
  - Fichiers joints et mentions `@` : ajoutés au message en `@chemin`, la syntaxe de Claude Code. Un fichier hors du projet est copié dans `<projet>/.mirador/attachments/` (ignoré par git, 20 Mo au plus, effacé après 7 jours), car lire hors du dossier demande une autorisation.
  - Commandes `/` : un message de suivi peut maintenant commencer par une commande qui s'envoie telle quelle (commandes de l'utilisateur et du projet, skills, `/compact`, `/plan`, `/review`, `/security-review`, `/init`). Celles qui ouvrent une fenêtre dans l'éditeur sont grisées ; `/clear` n'est jamais proposé ; les commandes des plugins ne sont pas listées.
  - « Liens et fichiers » : panneau repliable, son état est une préférence d'interface (gardée par l'app, pas dans les réglages du cœur). Une recherche web y figure par sa requête, sans adresse.
  - Nouvelle dépendance du cœur : `ignore` (pour respecter `.gitignore` dans la liste des fichiers de `@`).
  - Non vérifié dans le vrai Cursor : un suivi qui commence par `/review` ou qui porte une ligne `@fichier`.
- **Tauri** : pas de flou du système derrière le chat (voile seulement).

## Retours du 7 décembre (soir)

- **« Images et liens »** (remplace « Liens et fichiers ») : seulement ce que Claude montre, c'est-à-dire les images (vues ou citées par un chemin dans son texte) et les liens qu'il écrit. Les pages visitées, les recherches et les fichiers créés n'y figurent plus. Filtres « Tout / Images / Liens ».
- **Heure des conversations récentes** : celle du dernier message de l'utilisateur. Le cœur cherche ce message plus loin dans la transcription quand des images l'ont repoussé (jusqu'à 96 Mo depuis la fin). Il compte aussi les messages envoyés pendant que Claude travaille (`queued_command`).
- **Journée** : la frise va d'une heure avant la première activité à une heure après la dernière (ou maintenant), par pas de 1, 2, 3 ou 4 h, avec 7 intervalles au plus.
- **Workspaces de l'accueil** : ceux qui attendent d'abord, puis ceux qui tournent, puis ceux dont une fenêtre est ouverte, chaque groupe gardant l'ordre du cœur (`present::overview_order`). Le bouton « Ouvrir dans Cursor » devient l'icône de l'éditeur, avec un point comme dans le Dock quand une fenêtre du workspace est ouverte. Ce point n'apparaît que si les vignettes en direct sont activées (enregistrement de l'écran).
- **Demandes dans la conversation** : quand la conversation d'une session est au premier plan dans le chat, ses demandes (autorisation, question) s'affichent au-dessus du champ de saisie et l'encoche ne les montre pas. Elles n'ont pas de son non plus. La réponse demande toujours un clic.
- **Coller dans le chat** : images et fichiers collés deviennent des pastilles au-dessus du champ (« image.png 1462×682 ») ; un clic montre l'image.
- **Commandes dans la conversation** : une commande réussie n'a que la coche ; le code n'apparaît que s'il n'est pas 0.
- **Recherche des réglages** : elle trouve aussi les workspaces (nom, client, dossiers, masqués compris) et les règles d'autorisation.
- **Règles** : cartes à plat, sans ombre.
- **Tauri** : même chat (conversations, Images et liens, `@`, `/`, pièces jointes), bouton « Contexte », raccourcis en une touche, masquer les sessions inactives, pagination et ordre des workspaces par le cœur. Les couleurs viennent de `docs/charte/tokens.json` par un script, vérifié en CI (`tokens:check`).

## Retours du 7 décembre (nuit)

- **Sessions ponctuelles** : une session qu'aucun workspace ne couvre peut quitter « Non classé » sans qu'un workspace soit créé (« Ponctuelle ▾ » sur sa bande, clic droit dans Sessions sur Mac). Elle reste dans Sessions et dans les conversations, marquée « Ponctuelle », et ses demandes arrivent toujours dans l'encoche. « Toujours ponctuel dans ce dossier » ajoute le dossier exact, pas ses sous-dossiers, aux « Dossiers ponctuels » de Réglages › Workspaces ; un workspace qui couvre le dossier l'emporte toujours. « Sans workspace », dans le chat, lance la conversation dans un dossier libre (`~/Mirador` par défaut, créé au besoin) dont les sessions sont ponctuelles ; la détection ne propose jamais ces dossiers comme workspaces. Dans la Journée, les sessions ponctuelles ont leur propre ligne, « Ponctuel », après « Non classé ». Le choix fait sur une session est gardé dans SQLite ; les dossiers sont des réglages à part, pour qu'un ajout depuis une session n'entre pas en conflit avec l'enregistrement de Réglages.
- **Images des messages de l'utilisateur** : dans la conversation, comme dans Claude Code, une pastille « image.png 735×112 » au-dessus du texte ; un clic montre l'image. Les images collées dans l'éditeur sont lues dans la transcription (en base64) et écrites une fois dans le cache de Mirador (`chat-images/`, effacé après 7 jours) ; celles jointes depuis Mirador (`@.mirador/attachments/…`) quittent le texte et deviennent des pastilles.
- **Flèche vers le bas** : quand on remonte dans une conversation, un bouton rond ramène au dernier message.
- **« Images et liens »** : un clic montre l'image ou ouvre le lien ; « Afficher dans la conversation » reste dans le menu du clic droit. Sous-titre « dans l'ordre d'envoi » retiré.
- **Sous le champ de saisie** : plus de ligne d'aide (↩, ⇧↩, dépôt de fichiers) ; le bouton d'envoi garde son info-bulle.
- **Coller** : ⌘V colle une capture ou des fichiers même quand le menu « Coller » ne les propose pas. Un texte de plusieurs mots qui vient avec son image (copie depuis un document, un tableur) se colle en texte.
- **⌘Z dans le chat** : le champ a son propre historique d'annulation. Celui de la fenêtre survivait au champ et faisait planter l'app (annulation sur un champ détruit).
- **Heure des workspaces** : « 15:07 » aujourd'hui, puis « hier », « avant-hier », « il y a 3 jours », « il y a 2 semaines », « il y a 4 mois » (jours du calendrier local, `present::day_or_clock`).
- **Workspace refermé** : un workspace vu ouvert dans une fenêtre de l'éditeur compte comme ouvert à ce moment (`last_opened_at`), à l'ouverture comme à la fermeture. Refermé, il reste juste sous ceux qui sont ouverts au lieu de retourner page 2. L'ordre prend la plus récente des deux heures : dernier message de l'utilisateur, dernière ouverture. Sur Windows et Linux, les fenêtres ouvertes ne sont pas encore détectées.
- **Tauri** : mêmes images, flèche, « Images et liens », collage, demandes dans la conversation (la fenêtre flottante ne les montre pas tant que la conversation est devant) et recherche des réglages (workspaces, règles). L'aperçu d'une image s'ouvre par-dessus le chat, pas en bulle.
- **Réponse proposée** (option, arrêtée par défaut, dans Choix du projet) : quand le tour de Claude est fini et que son message se termine par « Fait / À valider / Suite », le champ de suivi montre en italique une réponse courte, et Tab l'écrit dans le champ pour la modifier. Rien ne part sans ↩ : c'est la deuxième exception à « Mirador ne fait jamais travailler Claude », elle propose du texte et n'envoie jamais rien. Jev trie d'abord ce que la fin du message attend (feu vert, choix, confirmation, information que seul l'utilisateur a, rien). S'il ne voit rien à répondre, Haiku n'est pas appelé. Sinon, Claude Haiku écrit une ou deux phrases sur le ton des derniers messages de l'utilisateur, sans rien inventer. Avec Jev seul, une formule courte (« Vas-y ») ; avec Haiku seul, pas de tri. Une seule demande par message, gardée en mémoire. Délais courts (2 s et 5 s), et une erreur ne donne simplement pas de proposition. Ne partent que les trois lignes, plus pour Haiku les 3 derniers messages de l'utilisateur coupés à 200 caractères ; le réglage le dit mot pour mot. **Tauri** : la commande et le champ sont prêts, mais rien ne s'affiche tant qu'il n'y a ni champ de suivi ni page Clés API.
- **Grands écrans** : les pages (Aujourd'hui, workspace, Linear) vont jusqu'à 1 600 pt de large au lieu de 1 180 ; les colonnes souples des tables prennent la place. Colonne du coût élargie (« ≈ 278,80 $ » était coupé).
- **Durées** : au-delà d'un jour, « 2 j », « 7 j 20 h » ; au-delà de 30 jours, « 2 mois » (`present::duration`).
- **Icône de l'éditeur** : centrée dans sa ligne ; le point « ouvert » est dans la marge du bas et ne la pousse plus vers le haut.
- **Page d'un workspace** : plus de champ « Message à Claude » dans les lignes de session ; les messages de suivi passent par le chat (⌘K).
- **Début d'une session** : celui de la première ligne de sa transcription, même quand Mirador a d'abord reçu un hook plus tard (lancé après la session, hooks installés pendant). Ces sessions affichaient « moins d'une minute » de durée. Une durée sous la minute s'écrit « < 1 min ».
- **Texte collé** : `<pasted_content id="…">…</pasted_content>` perd ses balises dans les titres et les messages ; le texte collé reste.


## Retours du 8 décembre

- **Fenêtre d'un dossier seul** : quand deux workspaces listent le dossier d'une fenêtre (un `.code-workspace` à deux dossiers et un workspace qui couvre tout le dossier parent), la fenêtre va au plus étroit (dossier le plus profond, puis le moins de dossiers) au lieu de n'aller à personne (`editor_windows::assign`). Une fenêtre « nord-connect » ouverte seule va au workspace « Infra » qui la liste, comme ses sessions. Sa vignette porte le nom du dossier (« nord-connect », icône dossier) et sa légende dit « ouvert seul » (`editor_windows::folder_opened_alone`), parce que ce n'est pas la fenêtre du `.code-workspace`.
- **« Ouvrir dans Cursor » ramène la fenêtre ouverte** : partout (page du workspace, lignes, vignette), la fenêtre déjà ouverte sur le workspace passe devant (Accessibilité). Sans l'autorisation, Mirador ouvre le dossier que cette fenêtre montre seul, ce qui la ramène aussi, au lieu d'ouvrir le `.code-workspace` dans une nouvelle fenêtre.
- **Changement de conversation** : le chat garde la dernière page lue des 16 dernières conversations ouvertes et lit d'avance les 10 plus récentes (3 par tour). Une conversation déjà lue s'affiche tout de suite et se met à jour ensuite. Une conversation jamais lue est lue avant la liste. Chaque conversation a son fil, qui s'ouvre en bas sans défilement visible. « Lecture de la conversation… » n'apparaît qu'après 300 ms.
- **Usage dans le chat** : chaque fenêtre d'usage (5 heures, semaine) a sa barre, comme en pied de la barre latérale ; l'heure de reprise au survol. Mac et Tauri.
- **Taille du chat** : sur un grand écran, il grandit surtout en hauteur (jusqu'à 1 080 pt, 86 % de la fenêtre) et un peu en largeur (1 200 pt), la colonne de lecture restant à 720 pt pour garder des lignes lisibles. Mac et Tauri.
- **Vue d'ensemble** : la page d'accueil reprend ce nom (« Aujourd'hui » trompait dès qu'une session datait d'hier), avec l'icône grille de la charte. La case « Aujourd'hui » de la page d'un workspace garde son nom : elle compte bien la journée.
- **Anonymisation** : plus aucun nom de client réel dans le dépôt (charte, tests du cœur, fixtures Linear, décisions). Les noms inventés reprennent ceux des aperçus (Atelier Nord, Studio Bleu, Commissions…).
- **Dictée** : moteur d'Apple sur le Mac (SpeechAnalyzer, macOS 26), gratuit et local, relu par Claude Haiku en option. La dictée de Claude Code (`/voice`) passe par le compte claude.ai sans API publique : Mirador ne peut pas s'en servir. En option dans Réglages : ElevenLabs Scribe et Wispr Flow (clé API). Superwhisper n'a pas d'API : son propre raccourci écrit déjà dans le champ de Mirador. La dictée ne fait que remplir le champ, rien ne part sans ↩.
- **Sessions sans éditeur (essai)** : 6 fenêtres Cursor prenaient environ 5,4 Go, les 9 sessions `claude` environ 1,9 Go. Réglages › Éditeurs › « Sans éditeur », désactivé par défaut. Mirador lance le `claude` de l'utilisateur, interactif (`claude --session-id <uuid> -- <demande>`), dans un pseudo-terminal à lui (`core/src/hosted/`, portable-pty et vt100, aussi pour Windows et Linux plus tard), avec l'environnement du shell de connexion. Le chat devient la fenêtre de la session : « Lancer dans Cursor / Mirador » sous la demande, puis le champ de suivi habituel (collage entre crochets puis Entrée), « Interrompre » (Échap), « Arrêter », « Reprendre dans Cursor ». Chaque message est tapé par l'utilisateur ; pas de `claude -p` ni d'Agent SDK. Les écrans bloquants du terminal (confiance dans le dossier, thème, serveur MCP, « Entrée pour continuer ») s'affichent en carte dans la conversation ; la touche ne part qu'au clic. « Reprendre dans Cursor » arrête d'abord le processus (raccroché, puis tué après 4 s) puis rouvre la même conversation (`session=<id>`, même transcription). Quitter Mirador arrête ces sessions. Les demandes de ces sessions ne sont jamais renvoyées à un éditeur.
- **Onglets des questions** : quand Claude pose plusieurs questions d'un coup, un onglet par question (son titre court), une coche sur celles qui ont une réponse. Un clic sur une option l'enregistre et passe à la suivante sans réponse ; le choix multiple et « Autre » gardent leur bouton. Rien ne part avant « Envoyer les réponses », actif quand tout a une réponse ; une réponse modifiée perd sa coche jusqu'à confirmation. Une seule question : comme avant. Encoche, fenêtre, chat et Tauri (`QuestionFlowState`, `questionFlow.ts`).
- **File de l'encoche** : quand les demandes ne tiennent plus en hauteur (de l'encoche au Dock), une seule reste ouverte (la plus ancienne, ou celle sous le pointeur, ou celle choisie) et les autres se replient en lignes de 36 pt (indicatif, titre, « Question · il y a 2 min »). Un clic en ouvre une et replie l'autre. Une demande trop haute à elle seule défile entre son en-tête et ses boutons. Même règle dans la fenêtre flottante de Tauri.
- **Usage de Claude** : un clic sur « Forfait Claude » (barre latérale) ou sur les jauges du chat ouvre la page d'usage de claude.ai dans le navigateur (`usage::USAGE_PAGE_URL`). Mac et Tauri.

## Dictée dans le chat (8 décembre)

- **Geste** : un bouton micro dans la barre du champ, après « / », et ⇧⌘D (⌥⌘D masque le Dock). Pendant l'enregistrement : un petit point rouge fixe, le temps (« 0:07 ») et cinq barres qui suivent la voix, sans boucle. ↩, Échap, le bouton ou le bouton d'envoi arrêtent l'enregistrement ; le texte va au curseur, après ce qui est déjà écrit. Rien n'est jamais envoyé : ↩ ensuite, comme pour tout message. Arrêt automatique après 5 minutes.
- **Moteur par défaut : Apple, sur le Mac** (SpeechAnalyzer et SpeechTranscriber, modèle téléchargé par AssetInventory au besoin ; SFSpeechRecognizer sur l'appareil quand SpeechAnalyzer manque). Langue du système, français sinon. Les mots entendus s'affichent en gris au curseur pendant la dictée, hors du brouillon et de l'historique d'annulation.
- **En option, avec une clé dans Clés API** : ElevenLabs Scribe (`scribe_v3`, multipart) et Wispr Flow (WAV 16 kHz en base64, clé fournie par Wispr sur demande). L'audio part en entier à l'arrêt, envoyé par le cœur (`core/src/dictation`), donc aussi pour Windows et Linux. La clé est vérifiée sans rien dépenser : `GET /v1/models` pour ElevenLabs, un tiers de seconde de silence pour Wispr (un audio vide est refusé avant la clé).
- **Superwhisper** : pas d'API ; son propre raccourci écrit déjà dans le champ de Mirador. Une ligne le dit dans Réglages › Dictée.
- **Relecture par Haiku** (option, active par défaut dès qu'une clé Anthropic est là) : corrige termes techniques et anglais, ponctuation et erreurs évidentes, sans reformuler ni rien ajouter. « Relecture… » s'affiche pendant ce temps ; le texte relu remplace le texte dicté s'il n'a pas été touché, et ⌘Z revient au texte brut. Erreur, délai (5 à 15 s) ou réponse trop différente : le texte brut reste. C'est une troisième exception à « Mirador ne fait jamais travailler Claude » (après le choix du projet et la réponse proposée) : du texte proposé, jamais rien d'envoyé. La liste des exceptions de CLAUDE.md est à compléter.
- **Réglages › Dictée** : un onglet de plus, les trois moteurs en liste (ce qui part où, la clé manquante), puis la relecture. Les clés restent dans Clés API.
- **Autorisations** : micro demandé à la première dictée, phrases d'Info.plist en français ; reconnaissance vocale seulement pour SFSpeechRecognizer. Refusé : une phrase sous le champ et « Ouvrir Réglages Système ».
- **Écart à la charte** : le point rouge de l'enregistrement est en `danger` sans triangle : choix de cette étape, à valider.
- **Kyutai** (`stt-1b-en_fr`, anglais et français) : aucune API hébergée, ni chez Kyutai ni chez un fournisseur d'inférence ; il faudrait le télécharger (1 à 2 Go) ou tenir son propre serveur sur carte graphique. Apple reste le moteur du Mac ; Kyutai ne viendrait qu'en téléchargement facultatif si la qualité d'Apple déçoit.

## Partie Tauri et ombre de l'encoche (8 décembre, suite)

- **Ombre de l'encoche** : après une réponse, la fenêtre de l'encoche rétrécissait aussitôt et coupait l'ombre un instant. Ouverte, elle ne fait plus que grandir (sa partie vide est transparente et laisse passer les clics) ; elle reprend sa taille à la fermeture.
- **Vue d'ensemble sans défilement surprise** : un clic sur « Sessions » (ou « En attente », « Non classé ») dans la barre latérale défile jusqu'à la section, puis est oublié. Avant, il restait en mémoire et chaque retour sur la page redéfilait jusqu'à « Sessions ». Tauri oubliait déjà la section à chaque navigation.
- **« Autre projet » dans le chat** : le menu natif de macOS courait sur toute la hauteur de l'écran. À la place, une bulle de 280 pt de large : un champ « Filtrer » (nom ou client), puis neuf lignes environ qui défilent, le client à droite (utile pour deux projets au même nom). ↑↓, ↩, Échap. Tauri avait déjà une liste limitée à 280 px qui défile.
- **Réglages Tauri** : onglets « Clés API » (Anthropic, TypeSafe, ElevenLabs, Wispr Flow, vérifiées avant d'être gardées dans le trousseau du système, jamais réaffichées) et « Dictée », interrupteur « Sans éditeur » dans Éditeurs, entrées de recherche. Pas de clé Linear : l'app Windows/Linux n'a pas de page Linear. Une clé que le trousseau ne rend pas parle de macOS sur le Mac seulement ; ailleurs : « Clé dans le trousseau du système, encore verrouillé ».
- **Dictée sous Windows/Linux** : ElevenLabs et Wispr Flow seulement (`Engine::offered` dans le cœur). Aucun moteur n'est choisi d'office, puisque l'audio partirait chez un tiers : « Aucun moteur choisi » tant que l'utilisateur n'en a pas pris un. Capture par `cpal` dans `src-tauri` (WASAPI, ALSA servi par PulseAudio ou PipeWire) plutôt que `getUserMedia`, que WebKitGTK livre désactivé ; d'où `libasound2` pour le paquet deb. Conversion en PCM 16 kHz et placement du texte au curseur dans le cœur (`dictation/audio.rs`, `dictation/splice.rs`). Ctrl+Maj+D ; Ctrl+Z juste après la relecture revient au texte brut. La dictée marche aussi dans le champ d'une session sans éditeur.
- **Sessions sans éditeur sous Windows/Linux** : même cœur que sur le Mac (`launch_hosted`, suivi, Interrompre avec Ctrl+., Arrêter, Reprendre dans l'éditeur, cartes des écrans bloquants, arrêt de toutes les sessions à la fermeture). Le suivi d'une session ouverte dans l'éditeur reste désactivé, avec une phrase : il faudrait automatiser le système pour coller dans l'éditeur.
- **Pas encore fait côté Tauri** : rien n'a tourné sous Windows ni Linux (micro, trousseau, `claude`).
- **« Ouvrir » vers le chat sous Windows/Linux** : sur une demande ou une session lancée dans Mirador, « Ouvrir » (fenêtre flottante, cartes de demande, bouton d'éditeur d'une session dans la page d'un workspace) montre la fenêtre principale et ouvre son chat sur la conversation, comme sur le Mac. Le choix se fait dans la partie Rust de Tauri (`open_in_editor`, `open_session`), d'après `hosted`, que la FFI donne désormais aussi pour une demande ; la fenêtre principale reçoit l'événement `open-conversation`. Les autres sessions s'ouvrent dans leur éditeur, comme avant.

## Noms, accent, icône, « En cours » (8 décembre, soir)

- **Noms et épingles des sessions** : Mirador lit les noms que Claude Code donne (dernier `custom-title` du transcript, puis `custom-title.json`, `ai-title`, dernier message), et « Renommer… » ajoute au transcript la ligne `custom-title` que l'extension écrit elle-même, pour que le nom se retrouve dans Claude Code. Limite : un `claude` qui tourne sur la session n'est pas prévenu et peut réécrire l'ancien nom plus tard. L'épingle est propre à Mirador (migration 10, `session_names`, `session_pins`). Le marque-page vient des signets de l'extension (`session-bookmarks`), en lecture seule. Les groupes de l'extension (`state.vscdb`) ne sont jamais touchés.
- **« Couleur d'accent du Mac »** (« du système » sous Windows et Linux) : une pastille multicolore en tête du nuancier. L'accent n'est jamais enregistré, seulement suivi. Un accent presque gris ne colore que « En cours », et « En attente » garde l'orange. Détails dans la charte, « Signal et accent ».
- **Icône en couches** (Icon Composer) : macOS en tire lui-même les styles clair, sombre, transparent et teinté ; l'icône est donc compatible avec les thèmes du Mac. Pas d'ombre sous la bague ni sous la lentille : la charte interdit d'ajouter une ombre au symbole. Le verre et les reflets restent ceux du système.
- **« En cours » d'un STATUS.md** : la section « ## En cours : … » et ses cases donnent une jauge (« 3/7 ») dans la page du workspace, la Vue d'ensemble et l'en-tête du chat. Un workspace à plusieurs dossiers lit un STATUS.md par dossier, le plus récent en premier ; le chat prend celui du dossier de la session. Relecture toutes les 2 s, seulement pour les workspaces au travail et seulement si le fichier a changé.
- **« En cours » par session** : un STATUS.md peut porter plusieurs sections « En cours », une par tâche. Chaque section revient à la session qui l'écrit, d'après les hooks PostToolUse Edit, MultiEdit et Write sur ce fichier (migration 12, `task_owners`). Mirador compare l'avant et l'après quand il le peut, sinon les titres touchés, sinon la section qui contient le texte écrit ; un Write sans version d'avant ne prend jamais la section d'une autre session. Une section retirée perd son attribution. Une section sans session connue s'affiche sans nom. Le chat montre les tâches de sa session ; la page du workspace et la Vue d'ensemble les montrent toutes, chacune avec le nom de sa session.
- **Règle STATUS.md dans CLAUDE.md** : sans elle, Claude ne tient pas de STATUS.md et Mirador n'a rien à montrer. Le premier lancement et Réglages › Intégrations proposent d'ajouter un bloc délimité (`<!-- mirador:status-rule:start v1 -->` … `end`) à `~/.claude/CLAUDE.md`, en phrases impersonnelles. Rien n'est écrit sans clic ; copie `CLAUDE.md.bak.<date>` avant ; le reste du fichier ne change pas. Mirador reconnaît une règle écrite à la main (« Règle personnelle détectée ») et un bloc d'une version plus ancienne.
- **Barre d'outils sous macOS 27** : le système dessine la barre sur une bande à part, plus claire que la page, met le titre à 4 pt de la barre latérale et colle les compteurs au bord. La barre de titre redevient transparente, sans séparateur (`titlebarAppearsTransparent`), et la page passe dessous comme sous macOS 26. Le titre s'aligne sur celui de la page (24 pt) et les compteurs sur son bord droit.
- **Sessions d'un workspace** : « Ouvrir dans Cursor » devient l'icône de l'app, comme sur la Vue d'ensemble (Mirador pour une session sans éditeur). Le cœur donne l'identifiant de l'app de chaque session (`opens_in_bundle_identifier`). Tauri garde son icône générique.
- **Chat plus fluide** : le coût d'un changement de conversation venait de la mise en page des lignes, du Markdown relu à chaque passage et des détails (modèle, liens, outils) posés les uns après les autres. Le Markdown est mis en cache par message et préparé hors du fil principal ; tout se pose en une seule passe (environ 119 → 53 ms de travail en debug pour une conversation lue d'avance). Une vue défilante par conversation reste nécessaire : la partager accélérait la première image mais laissait le fil loin de son dernier message une fois sur deux. Reste environ 50 ms, propres à SwiftUI.
- **Ouvertures animées** : un bloc d'outil passe de sa ligne à sa carte en suivant la hauteur (0,2 s, chevron qui tourne), comme « + N actions », les règles des Réglages, la commande complète d'une demande ; la liste @ et / entre en fondu. Rien n'est animé avec « Réduire les animations ». « Images et liens » : voir plus bas.
- **Dépliage, changement de conversation, « Images et liens » (9 décembre)** : un bloc d'outil qu'on ouvre ou ferme ne bouge plus (0 pt mesuré au repos et à chaque image, contre jusqu'à 750 pt quand le fil était en bas) : le fil retient sa position juste avant l'ouverture animée, et ne se colle au bas que pour un nouveau message. Une autre conversation entre en fondu (0,18 s, 4 pt de montée), son titre aussi ; l'ancien titre part d'un coup pour ne pas se tronquer. Le panneau « Images et liens » glisse depuis le bord droit pendant que le fil se resserre (0,2 s), l'en-tête ne bouge plus. Compromis : la carte du chat garde toujours la largeur « avec liens », la colonne de lecture restant plafonnée et centrée ; une carte plus étroite liens fermés ferait revenir le saut de l'en-tête. Rien de tout cela avec « Réduire les animations ». Même chose dans Tauri (`ResizeObserver`, `element.animate`, `flex-basis`).
- **Autorisations perdues entre Mirador et l'éditeur** : le hook croyait une autorisation donnée dans l'éditeur dès qu'un enfant de Claude Code lançait une commande aux mêmes 80 premiers caractères, souvent celle d'un autre sous-agent (`cd <dossier> && …`). Il partait sans décision, et la demande ne se réglait plus que dans Cursor. Il compare maintenant la commande entière, telle que `ps` l'affiche (`\012` pour un retour à la ligne), et ne retient qu'un shell lancé depuis qu'il attend : la même commande déjà en cours chez un autre agent ne compte plus.
- **Carte « Autorisation à donner dans Cursor »** : quand Claude Code montre malgré tout l'autorisation dans l'éditeur (`permission_prompt` sans demande ouverte), la carte reprend la commande de la demande fermée juste avant, si une seule correspond (même session, même outil, fermée il y a moins de 2 min, pas lancée depuis). Elle n'a qu'un bouton, « Ouvrir dans Cursor », jamais Autoriser. Elle ne part qu'aux étapes de son propre agent, plus au premier outil d'un autre agent. Option « Ramener l'éditeur » dans Réglages › Encoche, désactivée par défaut : elle montre la fenêtre, sans jamais répondre.
- **Écrans bloquants des sessions sans éditeur dans l'encoche** : un écran de Claude Code qu'aucun hook ne signale (confiance dans le dossier, autorisation dans le terminal…) entre dans la file de l'encoche après 1 s, comme une demande, et compte dans « en attente ». Ses boutons n'envoient leur touche que sur clic, une seule fois, et seulement si cet écran attend encore ; « Ouvrir » montre le chat. Une autorisation déjà couverte par une demande de hook n'est pas montrée deux fois. La même carte apparaît dans la Vue d'ensemble, la page du workspace et les deux fenêtres Tauri.

- **Accessibilité qui « ne marche pas » alors que l'interrupteur est activé** (9 décembre) : macOS lie l'autorisation à la signature de l'app. Une copie signée sans certificat (ad hoc) est reconnue par son empreinte, qui change à chaque build : l'interrupteur reste activé mais ne vaut plus pour la version suivante (journal de `tccd` : « Failed to match existing code requirement »). Depuis la signature « Apple Development », l'autorisation suit le certificat et tient d'un build à l'autre ; une ancienne entrée se répare en retirant Mirador (−) puis en le rajoutant (+). Le message le dit, nomme le volet selon la version de macOS (« Accessibilité » jusqu'à macOS 26, « Contrôle de l'appareil et accès aux données » à partir de macOS 27), et le chat comme le champ de suivi ont un bouton « Ouvrir Réglages Système ». L'avertissement disparaît quand Mirador revient au premier plan avec l'autorisation.
  - Couper puis remettre l'interrupteur ne suffit pas : macOS garde l'ancienne signature (journal de `tccd` : un seul évènement « Modify », aucun « Delete »). Il faut vraiment retirer puis rajouter, ou `tccutil reset Accessibility app.mirador.Mirador` puis activer Mirador quand macOS le propose.
- **Texte indicatif de Claude Code pris pour un brouillon** (9 décembre) : l'extension dessine le texte indicatif de sa zone de saisie (« Queue another message… », ou la réponse proposée par Claude Code) en CSS `::before`, et Chromium le met dans la valeur et le nombre de caractères de la zone : Mirador refusait chaque envoi (« Un brouillon attend déjà… »). La zone compte maintenant comme vide quand son seul enfant est un groupe sans classe, sans rien de modifiable, dont le texte est toute la valeur ; une zone qui ne contient que des blancs compte aussi comme vide. Banc dans un Chrome à part : un vrai brouillon, en texte simple ou dans un `<div>`, est modifiable, et une mention seule n'est pas dans un tel groupe : les deux restent des brouillons. Après le collage, la zone doit toujours contenir exactement le message.
- **Envoi depuis le chat : vitesse, focus, fenêtre réduite ou fermée** (9 décembre) : l'envoi prenait environ 7 s, dont 2,4 s d'attente fixe (ouverture du dossier, 900 ms, puis 1,5 s après le lien de l'extension), et Cursor restait devant. Maintenant :
  - l'arbre d'accessibilité de Cursor se construit dès le début ;
  - la fenêtre de la session passe devant, et le lien de l'extension part seul, sans rouvrir le dossier ;
  - le lien est sauté quand le titre de la fenêtre nomme déjà la conversation (le cœur compare l'onglet, coupé avec « … » ou à 200 caractères, au nom de la session) ; sinon Mirador attend que le titre la nomme, 1,5 s au plus ;
  - une fois l'envoi fini, l'app d'où il est parti repasse devant, et une fenêtre réduite retourne dans le Dock ;
  - si la fenêtre ou Cursor est fermé, Mirador ouvre le workspace, attend la fenêtre (20 s au plus), puis exige que son titre nomme la conversation (10 s au plus) avant de taper : une conversation restaurée avec la fenêtre pourrait être une autre ;
  - le temps de chaque étape va dans le journal du système (`app.mirador.Mirador`, catégorie `follow-up`).
  - Ce qui reste impossible : envoyer sans que la fenêtre passe devant un instant. L'extension ne reçoit un message que tapé dans sa zone, et macOS n'envoie les touches qu'à la fenêtre au premier plan.
- **Messages tapés pendant que Claude travaille** (9 décembre) : Claude Code les écrit d'abord comme une mise en file (`queue-operation`, sans le texte pour ceux de l'utilisateur), puis, s'il les remet pendant le tour, comme une ligne `attachment` de type `queued_command`, et non comme une ligne `user`. Le chat ne lisait que les lignes `user` et ne les montrait jamais. Il les montre maintenant, à l'endroit où Claude les a reçus. Ceux qui attendent encore la fin du tour ne peuvent pas s'afficher : le fichier n'a pas leur texte.
- **Réglages › Stockage** (9 décembre) : la place que prend chaque chose, et ce qui la vide.
  - Mesuré le 9 décembre : la base de Mirador (environ 5 Mo, demandes réglées effacées après 30 jours, réglable de 7 jours à 1 an), les images collées dans le chat (1,9 Mo, effacées après 7 jours), le cache de WebKit (34 Mo, pas de vidage automatique, bouton « Vider ») et les conversations de Claude Code (3,4 Go).
  - Mirador ne stocke pas les conversations : il lit celles de Claude Code (`~/.claude/projects`). C'est Claude Code qui les efface, après `cleanupPeriodDays` jours sans activité (30 par défaut). Mirador affiche ce réglage sans jamais écrire `~/.claude/settings.json`.
  - Les liens et les artifacts de « Images et liens » ne prennent pas de place : ce sont des renvois lus dans les conversations.
  - Le cœur mesure et rédige les lignes pour les deux apps. Chaque interface vide son propre cache par son moteur web (WebKit sur Mac, Tauri ailleurs), sans effacer de fichiers sous une vue web ouverte.
  - Idée pour plus tard : un abonnement Mirador avec stockage dans le cloud (historique, images, chats) et une IA intégrée pour ceux qui n'ont pas de clé d'API. Claude, lui, passe par l'abonnement Claude (Claude Code), jamais par l'API pour coder pour l'instant.
- **« Continuer dans Mirador »** (9 décembre) : une conversation de Cursor se poursuit dans Mirador, sans la fenêtre de l'éditeur. Mirador lance le vrai Claude Code interactif (`claude --resume <id>`, même conversation, même identifiant, sur l'abonnement) dans un terminal à lui, comme les sessions sans éditeur ; chaque message est tapé et envoyé par l'utilisateur.
  - Une conversation ne tourne qu'à un seul endroit : deux processus écriraient le même fichier et la mélangeraient (Claude Code le dit lui-même). Mirador lit la liste des processus de Claude Code (`~/.claude/sessions/<pid>.json`, jamais les fichiers `.key` à côté) pour savoir qui la tient.
  - Tenue par un onglet de Cursor au repos : Mirador lui demande de partir comme quand sa fenêtre se ferme (`SIGTERM`, 4 s au plus, jamais de façon forcée), puis la reprend. Claude qui travaille ou attend une réponse dans Cursor, un terminal ou un autre programme qui la tient : refusé, avec la raison.
  - Retour : « Reprendre dans Cursor » arrête la session de Mirador, puis rouvre la conversation dans Cursor (confirmation si Claude travaille, son tour serait interrompu). Si Cursor la rouvre de lui-même (« Open here anyway »), Mirador s'en aperçoit en 2 s au plus et lâche la sienne.
  - Derrière « Sessions sans éditeur (essai) » dans Réglages › Éditeurs, comme « Lancer dans Mirador ». Toujours après une confirmation.
  - Pas `claude -p` à chaque message : la conversation se couperait en deux entre Cursor et Mirador, les autorisations n'auraient pas d'écran, et la règle du projet l'interdit.
  - Pas encore sous Windows : Mirador ne sait pas encore demander à un processus de partir proprement ; la conversation doit d'abord être fermée dans l'éditeur.

## Plusieurs langues (9 décembre)

- **Un seul catalogue pour les trois parties** : `core/locales/en.json`, dont la clé est le texte français tel qu'il s'affiche (comme gettext). Le cœur le lit à sa construction, l'app Mac le reçoit par la FFI, l'app Tauri l'importe. Le français reste la langue de référence : pas d'identifiants à inventer, et un texte sans traduction s'affiche en français plutôt que vide. Les valeurs s'écrivent `{0}`, `{1}`… ; les pluriels suivent chaque langue (le français met 0 et 1 au singulier, l'anglais 1 seul) ; un même mot pour deux sens prend un contexte (« Annuler » : Cancel ou Undo).
- **Réglage « Langue »** dans Réglages › Général : Système (par défaut), Français, English. « Système » prend la langue du Mac, et l'anglais si Mirador ne la parle pas. Le changement vaut tout de suite dans l'app ; les menus et panneaux de macOS (Édition, Fenêtre, sélecteurs de fichiers) suivent au lancement suivant (`AppleLanguages`). Les textes de `Info.plist` (micro, reconnaissance vocale) passent par `en.lproj` et `fr.lproj`.
- **Vérifié par un test** : `cargo test -p mirador-core --test i18n_catalog` lit les appels `tr!`, `tr`, `t`… du Rust, du Swift et du TypeScript, et échoue s'il manque une traduction, s'il en reste une inutile, si les valeurs `{n}` diffèrent ou si le catalogue n'est pas trié. Les tests Rust tournent en français (`MIRADOR_LANGUAGE`, `.cargo/config.toml`).
- **Ce que Mirador écrit chez l'utilisateur suit sa langue** (retour d'Elouan : l'app doit servir à toutes les nationalités) :
  - la règle de `~/.claude/CLAUDE.md` est écrite dans la langue de Mirador (son texte passe par le catalogue), et Claude tient alors STATUS.md dans cette langue (« ## In progress: … », « Recently done »…). Un bloc de la même version dans une autre langue s'affiche « En place, dans une autre langue » et « Mettre à jour » le réécrit, après la copie datée ;
  - STATUS.md et les lignes de fin des messages (« Fait — À valider — Suite », « Done — To check — Next ») se lisent en français comme en anglais, quelle que soit la langue de Mirador : ce sont les mots de Claude ;
  - le refus sans message (« Denied from Mirador. »), la demande pré-remplie depuis Linear et les réponses toutes faites de « Réponse proposée » (« Go ahead ») sont dans la langue de Mirador ;
  - les consignes aux modèles (choix du projet, Jev, « Réponse proposée », relecture de la dictée) sont en anglais, la langue où ils suivent le mieux une consigne, sans imposer la langue de leur réponse : la réponse proposée prend la langue des derniers messages du développeur, la relecture garde celle de la dictée, le choix du projet ne renvoie qu'un identifiant ;
  - la dictée prend la langue du système (celle de Mirador si elle est choisie dans Réglages), l'anglais quand elle est illisible ou inconnue du moteur (avant : le français).
- **Restent en français** : l'aide de la commande `mirador` (outil de développement pour tester le cœur sans interface, pas livré avec l'app) et les données de démonstration des aperçus (`Debug/`, jamais montrées à l'utilisateur).
- **Changer de langue sans relancer** (13 décembre, retour d'Elouan : le bas de la barre latérale restait en français, et « Système » restait en anglais sur un Mac en français) :
  - « Système » : le cœur demandait à macOS les langues préférées de Mirador, où l'app Mac écrit la langue choisie (`AppleLanguages`, pour ce que macOS dessine). Revenu sur « Système », il relisait donc l'anglais. L'app lui donne maintenant les langues du Mac lui-même, lues dans le domaine global (`set_system_languages`), au démarrage et quand elles changent pendant que Mirador tourne (« Système » suit alors tout de suite).
  - Un texte écrit par le cœur et gardé suit la langue : les caches se relisent quand elle change (messages et liens du chat, réponse proposée, pages de la liste sous Windows et Linux), et les erreurs gardées (clé refusée, Linear, relevé du forfait) sont gardées comme raisons, mises en phrase à l'affichage. Côté Mac : le forfait de la barre latérale et du chat, les noms des couleurs et le Stockage sont relus aussitôt ; la barre latérale est reconstruite.
  - Restent dans l'ancienne langue jusqu'au geste suivant : un message d'erreur déjà affiché dans Réglages (raccourci, ouverture à la connexion). Ce que macOS ajoute lui-même aux menus (Dictée, Emoji, Plein écran) suit au prochain lancement.
  - Vérification : `MIRADOR_CHECK_LANGUAGE=1 Mirador --render-window-previews <dossier>` ouvre la vraie fenêtre hors écran, passe chaque page du français à l'anglais et retour, cœur compris, et lit les textes sur la capture (`MIRADOR_CHECK_LANGUAGE_DIR` garde les images).
- **Ne changent qu'au prochain affichage** : une notification déjà affichée, une erreur gardée (clés d'API, démarrage de Tauri) et la consigne d'une image envoyée seule.

## Lignes de fin en option et désinstallation (10 décembre)

- **Les lignes de fin deviennent une règle de Mirador, en option** : « Réponse proposée » et le résumé sous une session partent des lignes « Fait — À valider — Suite » qui terminent une réponse de Claude. Seul le `CLAUDE.md` personnel d'Elouan les demandait : chez un autre utilisateur, « Réponse proposée » ne proposait jamais rien.
  - Un deuxième bloc dans `~/.claude/CLAUDE.md` (`<!-- mirador:closing-lines:start v1 -->`), à côté de celui de STATUS.md et indépendant de lui : chacun s'ajoute, se met à jour et se retire seul (Réglages › Intégrations › « Règles dans CLAUDE.md »), toujours après une copie datée. Un seul bloc à deux parties aurait obligé à le réécrire chaque fois que l'option change, et n'aurait pas su ne contenir que les lignes de fin chez quelqu'un qui tient déjà STATUS.md avec sa propre règle.
  - Le texte est dans la langue de Mirador (« Done — To check — Next » en anglais) ; ses trois mots sont ceux que Mirador lit, ce que vérifie un test.
  - Une règle à soi qui demande déjà ces lignes (« Fait — À valider — Suite » sur une même ligne) compte comme en place : rien n'est proposé. Les blocs de Mirador ne comptent pas comme une règle à soi (la règle anglaise de STATUS.md nomme « Recently done, To validate, Next step »).
  - À l'accueil, une case « Aussi les lignes de fin des réponses », cochée par défaut : le même clic sur « Ajouter à CLAUDE.md » écrit les deux blocs, en une seule écriture et une seule copie.
- **« Désinstaller Mirador »** (Réglages › Général, tout en bas) : avant de mettre Mirador à la corbeille, retirer ce qu'il a écrit chez Claude Code. Sans cela, Claude Code appellerait à chaque événement un `mirador-hook` disparu avec l'app, et suivrait encore les règles de Mirador.
  - Retirés, après confirmation : les hooks et la ligne d'état de `~/.claude/settings.json` (copie `settings.json.bak`, la ligne d'état de l'utilisateur revient), les blocs de Mirador dans `~/.claude/CLAUDE.md` (copie datée), l'ouverture à la connexion. Mirador quitte ensuite. Une erreur sur un fichier le laisse tel quel, Mirador reste ouvert et l'affiche.
  - Restent, et la confirmation le dit : les règles « Toujours autorisé » (celles de Claude Code, écrites sur les clics de l'utilisateur, utiles sans Mirador), l'historique et les réglages de Mirador dans son dossier de données, ses clés d'API dans le trousseau.
  - Le cœur dresse la liste et retire (`core/src/uninstall.rs`) ; chaque app ne fait que retirer son élément d'ouverture à la connexion et quitter.

## Thème de l'encoche et README (10 décembre)

- **« Thème de l'encoche »** (Réglages › Encoche ; « Thème de la fenêtre flottante » sous Windows et Linux) : Sombre (par défaut, demandé par Elouan), Clair, ou « Comme l'app », qui suit le thème choisi dans Général. La charte voulait l'encoche noire dans les deux thèmes ; ce n'est plus que la valeur par défaut.
  - Un réglage à part, et pas l'encoche qui suivrait le thème de l'app : sinon elle serait devenue claire chez tous ceux dont le Mac est en clair.
  - Repliée contre l'encoche matérielle, elle reste noire quel que soit le réglage : claire, elle ferait deux taches de chaque côté du noir de l'écran. Ouverte, elle prend le thème choisi. La capsule d'un Mac sans encoche et la fenêtre flottante le suivent toujours.
  - Les couleurs écrites en dur (blancs translucides, rouge de Refuser, noir de la commande) deviennent des tokens `notch-*` avec une valeur par thème ; le sombre garde les mêmes valeurs sur le Mac. Le nombre de demandes a son token (`notch-signal-text`) : l'orange du signal n'a que 2,6:1 sur un fond clair.
- **Captures du README** : `scripts/readme-images/run.sh` les redessine toutes depuis les aperçus de l'app Mac, en anglais et avec des données inventées, dans une copie du dépôt. Le README montre l'encoche et la Vue d'ensemble en sombre et en clair côte à côte : avec `<picture>` seul, un visiteur de GitHub en clair ne voyait jamais le sombre. À chaque mise à jour visible, le README et ses captures sont à revérifier (règle dans `CLAUDE.md`).

## Ajouter des règles, fermeture et ombre de l'encoche (10 décembre, suite)

- **Ajouter des règles « Toujours autorisé »** (Réglages › Règles › « Ajouter », Mac et Tauri) : jusqu'ici l'onglet ne savait que lister et retirer. Un champ de plusieurs lignes, le choix du fichier (« Tous les projets » ou un workspace), et sous le champ chaque règle telle qu'elle sera écrite.
  - Une règle par ligne : une règle de Claude Code, ou une commande seule, qui devient `Bash(…)`. Une liste copiée d'un `settings.json`, entière ou en partie, marche aussi. Seule sa liste `allow` est reprise ; un JSON coupé qui nomme `deny` ou `ask` est refusé en bloc, pour qu'une règle interdite ne devienne jamais autorisée.
  - Ce que Claude Code ignorerait sans le dire (`Write(chemin)`, `WebFetch` sans `domain:`, parenthèse oubliée…) est signalé et pas écrit ; ces lignes restent dans le champ. Une règle déjà là, ou déjà autorisée pour tous les projets, n'est pas écrite deux fois.
  - Pas de deuxième confirmation : la liste de ce qui sera écrit et le bouton « Ajouter 3 règles » en tiennent lieu. Une seule écriture, après copie du fichier en `.bak`, et seulement dans les fichiers proposés.
  - « Toujours autoriser » sur une demande ne change pas : Claude Code écrit la règle lui-même. Ici c'est Mirador qui écrit, sur le clic de l'utilisateur.
- **« Refermer après une réponse »** (Réglages › Encoche, activé, 1 s ; de 0,5 à 5 s) : l'encoche ne se refermait que quand le pointeur la quittait, or après « Autoriser » il est encore dessus. Elle rentre maintenant d'elle-même quand il ne reste rien à répondre. S'il reste une autre demande, elle reste ouverte ; une notification, qui se règle dans l'éditeur, ne compte pas. Tant que le pointeur n'a pas bougé, elle ne se rouvre pas. Sous Windows et Linux, la fenêtre flottante disparaissait déjà après la dernière réponse.
- **Ombre de l'encoche coupée par moments** : une photo de l'écran prise par Elouan la montre coupée net dans un rectangle, environ 8 pt autour de l'encoche, alors que la capture d'écran la montre entière. L'ombre était calculée par macOS (`.shadow`), hors du bloc qui la porte, et l'affichage l'oubliait parfois dans la zone à dessiner. Elle est maintenant une image, dessinée une fois par hauteur d'encoche et gardée : du contenu comme un autre. Même aspect à l'arrêt, mesuré avant et après.
  - Écartés : un `Canvas`, comme pour les cartes des Réglages (il perdait l'ombre d'un côté pendant l'ouverture), et une ombre portée par le fond seul (encore une ombre de macOS).
  - Le défaut ne se voit pas dans une capture, donc pas non plus dans les vérifications hors écran : c'est à l'écran que la correction se juge.
- **Vérification** : `MIRADOR_CHECK_REAL_WINDOW=1` avec `--render-window-previews` ouvre aussi, hors écran, le vrai panneau de l'encoche et le formulaire des règles, et dit si l'ombre touche un bord et si l'encoche se referme.

## MacBook Pro à îlot (10 décembre, suite)

- **Deux sortes d'écrans** : l'encoche classique (dont le 14" M6 de 2026), et les MacBook Pro 2026 à écran OLED, où la caméra est dans un trou sous le bord. macOS y dessine son propre îlot noir, au-dessus de toutes les fenêtres, et l'élargit quand le micro sert. Elouan veut que Mirador marche sur les deux.
- **Mesures**, publiées par deux développeurs qui ont la machine ([blurt #113](https://github.com/AGIHunt/blurt/pull/113), [bmeet #6](https://github.com/baakhoff/bmeet/issues/6)), concordantes à l'échelle près : trou de 59 pt, bande de 40 pt, îlot de macOS d'environ 60 × 33 pt au repos et 140 pt élargi. Apple n'en publie pas, et macOS 27 ne donne pas aux apps Mac d'accès à l'îlot.
- **Reconnaître l'îlot** : moins de trois fois plus large que haut (59 × 40, contre 185 × 32 pour une encoche). Une proportion, pas une largeur, qui change avec l'échelle de l'écran.
- **Au repos**, Mirador se cache sous l'îlot de macOS : dessiné comme une encoche, il laisserait une tache noire autour. **Quand une demande attend**, le logo et le compteur se placent là où ils seraient autour d'une encoche, hors de l'îlot élargi. **Ouverte**, l'encoche devient une carte arrondie de tous les côtés, 5 pt sous le bord.
- **Survol et clic** : l'îlot de macOS est au-dessus et peut garder la souris pour lui. Sur ces écrans seulement, Mirador suit la position du pointeur (mouvements et clics de souris, jamais le clavier ; aucune autorisation demandée) : passer sur l'îlot ouvre l'encoche et ne la referme pas.
- **Icône de la barre des menus** : gardée si celle du Dock est aussi désactivée, comme sur un Mac sans encoche, puisque rien ne se voit au repos.
- **Vérification** : `MIRADOR_CHECK_REAL_WINDOW=1` joue ces cas sur un écran et avec un pointeur simulés ; `--render-previews` dessine l'îlot de macOS par-dessus (`island-*.png`). Les aperçus de l'encoche classique n'ont pas changé. Reste à voir sur la vraie machine : l'alignement, le survol, et ce que fait l'îlot de macOS quand il s'agrandit (musique, AirDrop) pendant que Mirador est ouvert.

## Monnaie des montants, logo dans l'encoche (10 décembre, suite)

- **« Monnaie »** (Réglages › Général, Mac et Tauri) : l'équivalent API s'affiche dans la monnaie choisie, partout où il y avait des dollars. 30 monnaies : celles dont la Banque centrale européenne publie un cours, plus l'euro. « Système », par défaut, prend la monnaie de la région de l'ordinateur (l'app Mac la lit dans macOS, sous Windows et Linux le cœur la déduit du pays de la langue).
  - **Cours** : le fichier public de la BCE (`eurofxref-daily.xml`), sans clé ni compte, mis à jour chaque jour ouvré. Lu au démarrage, puis quand il a plus de 6 h. Écarté : Frankfurter, qui republie le même cours mais n'a pas répondu à l'essai. Aucune requête si les montants sont en dollars.
  - **Sans réseau** : le dernier cours lu, gardé dans la base. Si aucun n'a jamais été lu, les montants restent en dollars et l'app le dit ; jamais de cours écrit en dur.
  - **Une seule conversion**, au moment d'écrire le montant (`core/src/currency.rs`). La base et les calculs restent en dollars, comme les tarifs d'Anthropic. L'historique est donc converti au cours du jour, pas à celui de l'époque : c'est un ordre de grandeur, pas une facture.
  - **Écriture** : le symbole quand il n'y a pas de doute (€, £, ¥…), sinon le code (CHF, CAD). Pas de centimes pour le yen, le won, le forint, la couronne islandaise et la roupie indonésienne ; au-delà du million, « 7,6 M IDR », pour tenir dans les colonnes. Le détail des coûts donne le cours et sa date.
- **Logo à la place du carré** (demande d'Elouan) : la fenêtre montrait déjà le logo pour « En attente », l'encoche gardait un carré. C'est maintenant le même signe partout : encoche repliée (il pulse, comme le carré avant lui), en-tête de l'encoche ouverte, capsule des Mac sans encoche, fenêtre flottante sous Windows et Linux.

## Page « Activité » (9 et 10 décembre)

- **But** : voir d'un coup d'œil un jour, une semaine ou un mois de travail, et les périodes d'avant (Mac et Tauri) : tokens et équivalent API, temps actif, sessions, répartition par workspace, usage du forfait Claude. La page s'ouvre sur « Semaine ».
- **Un historique à part** : Claude Code efface ses conversations après `cleanupPeriodDays` jours (30 par défaut). Mirador garde donc dans sa base les chiffres de chaque session, jour par jour (migration 13), jamais le texte. Une conversation effacée garde ses chiffres, et une relecture ne baisse jamais un jour déjà enregistré. Ce qui avait été effacé avant la première lecture est perdu.
  - Lecture en arrière-plan 20 s après le lancement, puis toutes les 10 min et à l'ouverture de la page ; seules les conversations qui ont changé sont relues.
  - Ne comptent pas : `claude -p`, l'Agent SDK et les dossiers temporaires, dont les appels de Mirador à Haiku.
- **Temps actif** : les minutes où Claude écrit, plus ses pauses de 5 min ou moins, la même règle que la frise « Journée ». Deux sessions en même temps comptent une seule fois. C'est le temps de travail de Claude, pas celui de l'utilisateur.
- **Comparaison** : avec la période d'avant, sur autant de jours qu'il s'en est écoulé dans celle en cours. Un mardi se compare donc à lundi et mardi derniers, pas à la semaine entière ; aujourd'hui se compare à hier jusqu'à la même heure.
- **« Jour »** (10 décembre) : les tokens heure par heure et le fil de la journée, une ligne par workspace. Les heures n'étaient pas gardées avant la migration 14, qui fait relire une fois les conversations encore présentes. Un jour dont les conversations sont déjà effacées garde ses totaux, sans ses heures : ses barres montrent alors le temps actif, et la page le dit.
- **Forfait Claude** : chaque relevé de quota est gardé quand il change. Une fenêtre de 5 h sans relevé (Claude Code fermé) est inconnue, pas vide.

## CI plus courte (13 décembre)

- **Une seule fois par changement** : la CI tourne sur une pull request, ou sur `main` après la fusion, plus pour chaque push d'une branche (elle tournait deux fois par push quand une pull request était ouverte). Un nouveau push arrête la CI du précédent. Une pull request ou une fusion qui ne change que du texte (`*.md`, `docs/`) ne lance pas les tests Rust ; sur une pull request qui touche au code, GitHub regarde tous ses changements, et un push de texte seul relance donc la CI.
- **Tests sur les trois systèmes à chaque pull request**, comme le voulait le plan ; la compilation finale (LTO, la plus lente) seulement sur `main`, sans informations de débogage dans les compilations de test.
- **Paquets Windows et Linux** sur `main`, une version `v…` ou à la demande (Actions › Paquets › Run workflow, sur n'importe quelle branche) ; sur une pull request, seulement les contrôles de l'app Tauri sous Linux. Une erreur propre à Windows dans l'app Tauri se voit donc à la fusion, ou plus tôt en lançant le workflow à la main. Copies des paquets gardées 14 jours.
- **Paquet Mac non signé** (13 décembre, choix d'Elouan : pas de compte Apple Developer pour commencer) : le workflow « Paquets » construit aussi `Mirador_<version>_aarch64.dmg` (Apple silicon seulement) avec `bundle.sh`, signé ad hoc. Le README fait lever le drapeau de téléchargement par `xattr -dr com.apple.quarantine`, qui couvre aussi `mirador-hook`, ou passer par « Ouvrir quand même ». Sans vraie signature, le trousseau redemande l'accès aux clés à chaque version ; les autorisations restent, l'app étant reconnue par son identifiant. Une signature Developer ID passera par `MIRADOR_SIGN_IDENTITY`, déjà lu par `bundle.sh`.
- **Une seule page de version** : un tag `v…` construit les trois paquets, puis un dernier job vérifie que le tag suit les fichiers de version (`Cargo.toml`, `tauri.conf.json`, `package.json`) et prépare un brouillon unique avec tous les fichiers, à publier à la main. Avant, les jobs Windows et Linux créaient chacun le leur en même temps.

## Mises à jour depuis l'app (13 décembre)

- **Demande d'Elouan** : une recherche de mise à jour dans l'app, et une installation depuis l'app, même sans signature Apple. La recherche se fait à l'ouverture, puis toutes les 24 h tant que l'app reste ouverte. La version trouvée se télécharge en arrière-plan, puis l'app propose de l'installer. Le bouton doit se voir, pas seulement en bas des réglages.
- **Mac : Sparkle 2** (`apps/macos/Sources/Mirador/System/AppUpdater.swift`), embarqué par `bundle.sh` dans `Contents/Frameworks` et signé avec l'app.
  - **Ce qui fait foi** : le flux `appcast.xml` de la dernière version publiée et la signature EdDSA de l'image disque, vérifiée avec `SUPublicEDKey` (Info.plist). La signature Apple ne compte pas : un paquet ad hoc se met à jour pareil.
  - **Les clés** : la clé privée est dans le trousseau d'Elouan (compte « mirador ») et dans le secret `SPARKLE_ED_PRIVATE_KEY`. Si elle est perdue, plus aucune mise à jour ne passe, et chacun réinstalle une fois à la main.
  - **Installation au départ** : avec « Mises à jour automatiques », Sparkle télécharge la version et l'installe en quittant Mirador. D'ici là, il propose « Installer et relancer » dans la barre latérale (au-dessus de « Forfait Claude »), dans le menu de l'icône de la barre des menus et dans Réglages. C'est le comportement des apps Mac qui utilisent Sparkle.
  - **Aucune fenêtre de Sparkle (14 décembre, demande d'Elouan)** : la fenêtre de Sparkle passait au premier plan et attendait une confirmation. Mirador est maintenant le « pilote » de Sparkle (`SPUUserDriver`) : Sparkle cherche, vérifie la signature, télécharge et installe, Mirador affiche. Une recherche tourne dans la ligne Réglages › Mises à jour : un anneau dans le bouton, puis « Mirador est à jour. », l'échec (le détail de Sparkle au survol), ou le téléchargement de la version trouvée avec son pourcentage. Une fois téléchargée, « Installer et relancer » ; sans clic, elle s'installe en quittant. « Rechercher une mise à jour… » des menus ouvre Réglages sur cette ligne et y lance la recherche. Rien n'attend de confirmation, sauf « Installer et relancer ».
  - **Une recherche demandée télécharge ce qu'elle trouve**, même avec « Mises à jour automatiques » coupé : on l'a demandée. Une version trouvée en arrière-plan que Sparkle n'a pas pu télécharger seul attend le clic, qui la télécharge, l'installe et relance.
- **Windows et Linux : le greffon de mise à jour de Tauri** (`apps/desktop/src-tauri/src/updates.rs`). Il lit `latest.json` et vérifie la signature minisign de l'installateur (`plugins.updater.pubkey`). Les secrets `TAURI_SIGNING_PRIVATE_KEY` et `…_PASSWORD` ont leur copie dans le trousseau d'Elouan. Le téléchargement se fait en arrière-plan ; l'installation se fait seulement sur clic. Pas d'installation en quittant, le greffon ne le prévoit pas. L'installateur Windows ferme Mirador lui-même, après l'arrêt des sessions sans éditeur. Le `.deb` demande le mot de passe du système.
- **Exception à « tout dans le cœur »** : chaque système installe à sa façon, alors la recherche et l'installation restent dans l'app de chaque système. Le cœur garde le réglage (`check_for_updates`, actif par défaut) et le numéro de version (`app_version`).
- **Publication** : le job « Brouillon de la version » écrit `appcast.xml` et `latest.json` (`scripts/release/update_manifests.py`). Avant, il vérifie la signature de l'image disque avec la clé publique de l'app. Les notes viennent du message du tag annoté. Une version n'est proposée qu'une fois son brouillon publié : les deux apps lisent `releases/latest/download/`, qui ignore les brouillons.
- **Visibilité** : « Mises à jour » passe en tête de Réglages › Général. « Rechercher une mise à jour… » est dans le menu Mirador (Mac) et dans le menu de l'icône de la zone de notification (Windows, Linux).
- **0.1.0** n'a pas de mise à jour intégrée. Son brouillon reste non publié : la première version publique est la 0.2.0.
- **L'annonce d'une version est posée sur la liste de la barre latérale** (16 décembre), pas empilée dessous : son arrivée donnait à la liste la hauteur de toutes ses lignes, le haut sortait de la fenêtre et ne se défilait plus. La molette sur l'annonce fait défiler la liste. Vérifié par `MIRADOR_CHECK_SIDEBAR=1 Mirador --bench-chat-switch <dossier>`.

## Lecture du chat, comme la nouvelle interface de Claude Code (15 décembre)

- **Demande d'Elouan** : faire le tour de la nouvelle interface de l'extension Claude Code (2.1.347, « Use new look ») et reprendre dans le chat ce qui manquait. Repris, sur Mac, Windows et Linux :
  - **La demande en haut du fil** : celle dont on lit la réponse reste affichée, avec la précédente et la suivante (⌥⌘↑, ⌥⌘↓ sur Mac). Un clic y remonte.
  - **L'heure** sous chaque réponse terminée, et une ligne de jour quand la date change.
  - **Copier** une réponse (son Markdown) ou un bloc de code.
  - **Rechercher dans la conversation** (⌘F) : le cœur cherche dans toute la conversation, pas seulement dans les pages déjà lues, et Mirador lit les pages qu'il faut pour y aller. Les mots trouvés ont un fond de la couleur d'accent, jamais orange.
  - **Vue concentrée** (⌃⌥F) : les messages seuls, les outils d'un tour repliés en une ligne.
  - **Modifications** : « +2,8 k −217 » dans l'en-tête ouvre la liste des fichiers changés par Claude, à la place d'« Images et liens » ; un clic mène au changement. Compté dans le transcript, donc sans les changements faits par une commande.
  - **Vrais tableaux**, et les commandes nommées par ce qu'elles font (la description que Claude leur donne).
- **Fil du Mac** : une longue conversation s'ouvre à sa fin, et le message qu'on lit ne bouge plus quand une page plus ancienne arrive. Une page n'est demandée à l'ouverture que si le fil est plus court que la fenêtre.

## Fenêtres détachables sur Mac (15 décembre)

- **Petite fenêtre flottante**, en plus de l'encoche (demande d'Elouan : avec plusieurs écrans, on ne voit pas toujours l'encoche). C'est le contenu de l'encoche dans une fenêtre à part, au-dessus des autres, sur tous les bureaux et par-dessus les apps en plein écran.
  - **L'ouvrir** : le bouton de l'encoche ouverte, son clic droit, l'icône de la barre des menus, ou Réglages › Encoche. Elle revient au lancement suivant.
  - **Au repos**, une capsule. Elle s'ouvre seule quand une demande arrive et se referme une fois tout répondu, après le même délai que l'encoche. Comme l'encoche, elle ne prend jamais le clavier à l'app en cours et ne répond à rien sans clic.
  - **Sa place** : on la glisse où l'on veut. Elle est tenue par le coin le plus proche de celui de l'écran, donc posée en bas, elle s'ouvre vers le haut. La première fois, elle va en haut à droite d'un écran qui n'a pas l'encoche. Écran débranché : elle passe sur le plus proche, et revient quand il est rebranché.
- **Conversation détachable** : « Détacher », dans l'en-tête du chat, met la conversation dans sa propre fenêtre. C'est le même chat, avec le même état : jamais deux ouverts à la fois.
  - **Au premier plan** par défaut, sur tous les bureaux ; l'épingle l'enlève. Écrire dedans laisse l'éditeur app active (`NSPanel` non activant).
  - **Étroite** (420 points), elle montre le fil seul ; un clic sur le titre ou ⌘K liste les conversations. À partir de 820 points, la liste s'affiche à côté. « Images et liens » et « Modifications » passent par-dessus le fil quand il n'y a pas la place. Le reste est dans « … ».
  - **Échap ne la ferme pas**, contrairement au chat de la fenêtre principale ; ⌘W oui, et ⌃⌥Espace la rouvre, brouillons gardés. « Réintégrer » la remet dans la fenêtre principale.
  - Une autorisation y garde tous ses boutons : l'onglet orange passe en bandeau au-dessus, et une demande trop haute défile.
- **Réglages gardés dans les préférences de l'app** (UserDefaults), pas dans le cœur : ils dépendent des écrans de ce Mac. Sous Windows et Linux, les demandes ont déjà leur fenêtre flottante ; la conversation n'y est pas encore détachable.
- **Vérification** : `MIRADOR_CHECK_WINDOWS=1 Mirador --bench-chat-switch <dossier>` fait vivre les deux vraies fenêtres hors de l'écran, clique, tape et prend les images (`MIRADOR_CHECK_DARK=1` pour le sombre).

## Version de dev, onglets, modèle et effort, signets (15 décembre)

- **Demande d'Elouan**, en essayant la 0.2.2 : une version de dev sur le Mac, un « + » et des onglets dans la conversation détachée, plusieurs fenêtres, le choix du modèle et de l'effort, un « @ » qui marche, la recherche et les signets de Claude Code, et une encoche détachée facile à trouver. Mac seulement pour l'instant ; le cœur est prêt pour Windows et Linux.
- **« Mirador Dev »** (`apps/macos/dev.sh`, `System/DevBuild.swift`) : une app à part, à côté de la version publiée, pour essayer le travail en cours sans attendre une version.
  - **Elle prend la place de la version publiée** le temps qu'elle tourne : celle-ci se ferme, puis revient quand on quitte Mirador Dev. Elle écoute au même endroit, donc les hooks de Claude Code lui parlent sans toucher à `~/.claude/settings.json`.
  - **Sur une copie des données**, refaite à chaque fois que la version publiée a tourné entre-temps. Une base plus récente n'abîme donc jamais la vraie ; ce qui est fait dans Mirador Dev n'en sort pas.
  - **Son icône** (`Resources/AppIconDev.icon`) est celle de Mirador, avec la lentille en bleu. Un fond indigo et un bandeau « DEV » n'ont pas plu à Elouan.
  - Pas de mise à jour par Sparkle : un nouveau passage de `dev.sh` propose « Relancer » dans l'app ouverte. macOS lui demande ses autorisations et l'accès au trousseau à part, une fois.
- **Onglets et fenêtres** (`Chat/ChatWindows.swift`) : chaque onglet a son propre état (conversation, défilement, recherche), tous partagent ce qui est lu et écrit (`ChatStore` : messages, brouillons, choix). Une conversation n'est ouverte qu'à un endroit ; la rouvrir montre son onglet.
  - La barre d'onglets apparaît à partir de deux onglets, ou de deux fenêtres détachées : un onglet seul se tire alors vers l'autre fenêtre. « + » ou ⌘T ouvre une nouvelle conversation, ⌘W ferme l'onglet, ⌃Tab et ⌘1 à ⌘9 passent de l'un à l'autre.
  - **Tirer un onglet hors de la barre** en fait une fenêtre ; le déposer sur une autre fenêtre l'y range, et sa fenêtre disparaît s'il y était seul. Déposé ailleurs, un onglet seul emmène sa fenêtre. Les mêmes déplacements sont dans « … » et au clic droit sur l'onglet, à côté de « Regrouper les fenêtres en onglets ». Les fenêtres et leurs onglets reviennent au lancement suivant.
  - **Détacher ne change pas la fenêtre principale** : « Nouvelle tâche », « Nouvelle session » et une conversation choisie là s'ouvrent dessus, en grand. Ce qui vient d'ailleurs (encoche, ⌃⌥Espace, notifications, barre des menus) va dans la fenêtre détachée, sauf si la fenêtre principale a le clavier. Une conversation déjà ouverte dans un onglet détaché y est montrée, d'où qu'on la demande.
  - Changer d'onglet rouvre le fil à sa fin, comme passer d'une conversation à l'autre.
- **Modèle, effort et Ultracode** : la note plus haut disait que `/model` changeait le réglage de toutes les sessions. C'est vrai du sélecteur de l'extension, pas de la commande avec sa valeur : essayé avec le `claude` de l'extension 2.1.347, `/model opus` et `/effort high` ne valent que pour la session en cours et laissent `settings.json` tel quel.
  - Le choix reste en attente dans Mirador (en couleur d'accent) et part avec le prochain message, en commandes envoyées juste avant lui. Pendant que Claude travaille, il attend le premier message envoyé après son tour.
  - **Session sans éditeur** : `claude --model --effort` au lancement. Une fois lancée, plus de choix : dans un terminal, `/model` deviendrait le défaut de toutes les sessions.
  - **Nouvelle conversation dans l'éditeur** : le lien de l'extension ne porte toujours ni modèle ni effort. Elle s'ouvre avec le réglage par défaut, à changer ensuite.
- **« @ »** : sans projet choisi, il ne montrait rien. Il propose maintenant les projets, puis leurs fichiers. Une conversation de plus de 7 jours retrouve son dossier, ou celui de son workspace si le sien n'existe plus. Les suggestions grises de macOS sont coupées dans ce champ : elles empêchaient de lire le mot en cours.
- **Recherche de conversations** (⇧⌘F) : un champ toujours en tête de la liste, qui cherche par titre, projet ou mots des messages, au-delà des 7 jours de la liste. Le cœur lit les transcripts par morceaux, garde leur texte en mémoire (jamais sur le disque), puis ne relit que ce qui s'ajoute.
- **Signets** : sur une conversation entière (bouton de l'en-tête, ⌘D, survol de sa ligne ou clic droit) ou sur une réponse de Claude, et réunis dans l'onglet « Signets » de la liste. Ceux de Mirador sont dans sa base (migration 16). Ceux posés dans Claude Code s'affichent aussi, en lecture seule : leur format n'est pas documenté, Mirador n'y écrit pas.
- **Encoche détachée** : c'est le nouveau nom de la « petite fenêtre flottante », introuvable sous ce nom. « Détacher » est écrit dans l'encoche ouverte, qui se détache aussi en la tirant vers le bas. Un bouton est à côté de « Réglages » dans la barre latérale, et un article dans le menu Fenêtre. Ouverte à la demande, elle se montre en entier quelques secondes avant de se replier.
- **Titres** : un message reçu d'une autre session (`<cross-session-message…`) ne sert plus de titre.

## Page Linear en couleur, détail d'une issue, retours sur le chat (15 décembre, suite)

- **Demande d'Elouan**, en essayant Mirador Dev : des cartes Linear moins hautes et en couleur, déplacées en entier, un détail au clic, le choix des colonnes, une recherche, des filtres plus lisibles, et la même chose dans la liste. Dans le chat : les tokens, des bulles séparées pour le modèle et l'effort, des signets faciles à poser.
- **Les couleurs de Linear** : labels, états, équipes et projets prennent la couleur qu'ils ont dans Linear (`core/src/linear/look.rs`). C'est la seule entorse à « rien d'autre n'est orange » : un label orange dans Linear reste orange ici. Ce qui attend garde son symbole et le mot « En attente ». Les couleurs trop pâles sont foncées sur fond clair.
- **Taille fixe** : deux lignes de titre au plus, les labels sur une ligne (« +2 » au-delà). Une carte terminée est moins haute, sans la ligne « Lancer ».
- **Déplacer une carte** (`Linear/LinearDrag.swift`) : le glisser-déposer du système ne montre qu'une copie translucide. Mirador déplace donc la carte lui-même : elle quitte sa place, suit la souris et se pose dans sa colonne. Près d'un bord, le tableau défile. Une colonne que l'équipe de l'issue n'a pas le dit et refuse la carte.
- **Détail** : un clic sur une carte ou une ligne ouvre un panneau à droite : description avec ses images, état à changer, sous-issues, liens, commentaires. « Ouvrir dans Linear » l'ouvre dans l'onglet Linear de Mirador, un autre bouton dans le navigateur. Le détail est lu à l'ouverture, pas avant.
- **Colonnes** : un menu « Colonnes » coche celles qui s'affichent, sur le tableau comme dans la liste. Les colonnes masquées ne sont plus demandées à Linear. Le choix est gardé ; la recherche, non.
- **Assignation** : des initiales sur une pastille grise ; les couleurs que Linear donne aux personnes n'ont pas plu à Elouan. Dans le filtre, le propriétaire de la clé n'apparaît qu'une fois, en « Moi ».
- **Workspace d'une issue** (`Linear/LinearWorkspacePicker.swift`) : une liste avec recherche remplace le menu du système, qui prenait toute la hauteur de l'écran. Le workspace choisi, les suggestions, puis les autres du plus récemment utilisé au plus ancien ; client et dossiers sous le nom ; ↑↓ et ↩.
- **Recherche** (⌘F) : d'abord dans les issues déjà lues, puis par Linear (titre, description, identifiant). Les huit premiers mots comptent.
- **Chat** : le total de tokens reste toujours visible (« 1,2 M » quand la place manque), y compris pour une conversation de plus de 7 jours et dans une fenêtre détachée. Un clic à côté ferme une bulle ou quitte un champ de recherche.
- **Contrôle** : `MIRADOR_CHECK_LINEAR=1` joue ces gestes dans une vraie fenêtre hors de l'écran. SwiftUI n'entend les gestes que dans l'app active : le contrôle fait croire à son propre processus qu'il l'est.
- **La couleur s'arrête à Linear.** Une couleur par workspace et par tag dans toutes les vues a été essayée, puis retirée le jour même : Elouan ne parlait que de la page Linear. Ailleurs, tout reste gris, un seul orange.

## « Suivi » (16 décembre, pour la 0.3)

- **Une page pour ce qui est fait mais pas fini**, tous projets réunis : les « À valider » des `STATUS.md`, à cocher, puis « Non publié » (fichiers non commités, branches à pousser). Dans la barre latérale sous la Vue d'ensemble, et ⌘4.
- **Une case cochée reste dans Mirador** (table `validated_items`, par dossier et par texte) : le `STATUS.md` n'est jamais écrit. Un point réécrit par l'agent revient à valider ; une case dont le point a quitté le fichier est oubliée. Un fichier absent garde les siennes (une autre branche peut être ouverte).
- **Git en lecture seule**, avec le `git` de l'utilisateur : ni `fetch` ni réseau, `GIT_OPTIONAL_LOCKS=0` pour ne jamais gêner le commit d'un agent, `core.fsmonitor=false` pour qu'un dépôt ne lance aucun programme. Sur un Mac sans les outils d'Apple, `git` n'est pas appelé : il ouvrirait une fenêtre d'installation. Lecture à l'ouverture de la page puis toutes les 30 s ; 1,9 s pour 57 dépôts.
- **Copies de travail** : les fichiers de chacune sont comptés sous leur dépôt, montré une seule fois même s'il est dans deux workspaces.
- **« Répondre »** : un brouillon qui cite le point, dans la dernière conversation active dans ce dossier si elle accepte un message, sinon dans une nouvelle conversation du workspace. Rien ne part sans l'utilisateur.
- **Pull requests** : celles de l'utilisateur, ouvertes, dans les projets affichés, lues avec l'outil `gh` déjà connecté. Aucune clé gardée par Mirador, une seule demande à GitHub pour tous les projets, toutes les 5 min quand la page est ouverte. L'état dit d'abord ce qui bloque (vérifications en échec, conflit, corrections demandées). Sans `gh`, une phrase dit comment l'installer.
- **Noms** : « À boucler » et « Ce qui traîne », jugés peu professionnels par Elouan, sont devenus « Suivi » et « Non publié ».
- **Branche dont la branche distante a été supprimée** : laissée de côté, c'est ce que laisse une pull request fusionnée. Un dépôt sans serveur distant n'a rien « à pousser ».
- **Dépôts sans activité depuis plus de 2 semaines : repliés** sur une ligne. Sur les dépôts d'Elouan, 40 sur 57 avaient du travail qui traîne.

## Codex à côté de Claude Code (16 décembre, pour la 0.3)

- **Chaque session porte l'outil qui la tient** (`agent`, Claude Code par défaut). Ce qui est propre à Codex reste dans `core/src/codex/`, qui traduit ses fichiers vers le modèle commun : fil, liens, modifications et recherche servent sans changement.
- **Lecture seule.** Mirador lit les sessions dans `$CODEX_HOME/sessions` (sinon `~/.codex`) et n'écrit rien chez Codex : ni configuration, ni hook, ni session. Les actions impossibles (renommer, répondre, continuer) ne sont pas proposées, et le cœur les refuse. « Répondre », sur la page « Suivi », passe par une session qui accepte un message.
- **Pas d'état « En attente ».** Les fichiers de Codex n'indiquent pas une demande d'autorisation : la session reste « En cours », puis « Au repos » après 10 min. L'afficher et y répondre demande des hooks dans `~/.codex/hooks.json`, approuvés par l'utilisateur avec `/hooks` : décision à prendre.
- **Format non garanti.** OpenAI ne présente pas le format de ces fichiers comme stable. Lecture établie sur le code source 0.178.0, jamais essayée sur une vraie session : à revérifier avec Codex installé, puis à chaque évolution.
- **Tokens sans coût.** Les tokens de Codex sont comptés, sans équivalent API tant que Mirador ne connaît pas les tarifs. Un modèle au tarif inconnu affiche « — », et non 0 $, Claude compris.

## « À relire » (16 décembre, pour la 0.3)

- **Une tâche terminée se relit sur une page** : la demande, ce que l'agent dit avoir fait, les vérifications avec leur vrai résultat, puis les modifications de chaque fichier. Dans la barre latérale entre « Sessions » et « Suivi », et ⌘5.
- **« Réussi » et « Échec » demandent une preuve** : le code de sortie quand la ligne de commande le laisse passer, ou les mots de l'outil (« test result: ok »). `cargo test | tail` ne prouve rien. Sans preuve : « Résultat inconnu », avec la raison. Le texte de l'agent n'est jamais pris pour une preuve.
- **Une vérification refaite remplace l'ancienne**, gardée à part sous « plus ancienne, refaite depuis ». « 3 fichiers modifiés depuis » signale un résultat qui ne vaut peut-être plus ; les documents n'y comptent pas.
- **Les modifications viennent de la conversation, pas de git** : ce que cet agent a changé, même si d'autres travaillent dans le même dossier. Ce qu'un script ou un sous-agent a modifié n'y est donc pas ; la page le dit quand elle le sait.
- **Étendue** : la dernière demande par défaut, ou toute la conversation.
- **Commentaires sur une ligne ou un fichier** : réunis en un brouillon dans la conversation, que l'utilisateur relit et envoie. Si la conversation ne reçoit pas de message (Codex), le brouillon s'ouvre dans une nouvelle.
- **« Marquer comme relu »** est le même état que partout ailleurs dans Mirador, et passe à la tâche suivante.
- **Fenêtre étroite** (moins de 760 points pour la page) : un menu « Tâche 1 sur 3 » remplace la liste.

## File de tâches et alertes (16 décembre, pour la 0.3)

- **File de tâches, par projet.** Une tâche ne part que sur un clic de l'utilisateur, par le lancement habituel. Elle quitte la file une fois le lancement réussi, et y reste sinon. La suivante est proposée sous la dernière session « À relire » du projet, jamais lancée seule.
- Un workspace qui a une tâche en file est validé : la détection le garde. Les fichiers joints à une tâche en attente échappent au nettoyage hebdomadaire.
- **Alertes : elles informent seulement**, sans son ni encoche ; rien n'est interrompu ni envoyé. « Ignorer » masque cette occurrence ; le même problème après un nouveau message de l'utilisateur est une nouvelle alerte.
- **Seuils réglés sur 73 vraies conversations** (23 000 commandes). Commande répétée : 3 échecs de la dernière commande de la ligne, dans le même dossier, car un agent réécrit la ligne entière à chaque essai. Allers-retours : le même passage remis deux fois. Conversation presque pleine : 90 % de la taille de ses deux derniers résumés automatiques, s'ils concordent à 5 % près ; la limite n'est jamais déduite du modèle.
- **Rythme du forfait** : seuils raisonnés et non mesurés, à revoir dès qu'une limite aura été atteinte.
- **Angles morts** : une commande suivie d'un filtre (`| tail`) cache son échec ; une modification faite par un script ne se voit pas.
- Le cœur des alertes ne connaît que des étapes neutres ; chaque outil a son adaptateur. Seul celui de Claude Code est écrit : pas encore d'alerte pour Codex.

## Agents isolés (16 décembre, pour la 0.3)

- **Une tâche peut se lancer dans une copie du projet** (worktree git), sur sa propre branche `mirador/<tâche>` : plusieurs agents travaillent sur le même projet sans se gêner. Par défaut elle se lance dans le projet, et le choix n'est pas mémorisé.
- **Les copies sont dans `~/.mirador/copies/<projet>/<tâche>`**, hors du dépôt : ni dossier non suivi dans le projet, ni recherche ou compilation en double. Leurs sessions restent rangées sous leur projet.
- **La fiche d'une copie est un fichier JSON à côté d'elle**, pas une ligne de la base : la version publiée et Mirador Dev ont chacune leur base. Mirador n'agit que sur les copies qui ont cette fiche, jamais sur un worktree fait par quelqu'un d'autre.
- **Créée, intégrée et supprimée sur clic seulement.** Rien n'est poussé.
- **« Intégrer »** est un `git merge` dans le dossier où la branche de départ est ouverte. Un conflit est détecté avant de toucher au projet ; si la fusion échoue malgré tout, elle est annulée et l'annulation vérifiée. Refusé tant qu'une session travaille dans la copie ou qu'un fichier n'est pas commité.
- **« Supprimer »** : du travail non commité ou non intégré n'est supprimé qu'après confirmation de la perte exacte ; si le nombre de fichiers ou de commits change entre-temps, la question est reposée.
- **Les fichiers ignorés par git** (`.env`, dépendances) ne sont pas dans la copie ; ceux qu'on y ajoute partent avec elle, sans question.
- **Pas sous Windows pour l'instant** : git y refuse les chemins `\\?\C:\…` que donne `canonicalize`, et l'écran n'y existe pas encore. Les tests concernés ne tournent que sur Mac et Linux ; à reprendre avec cet écran.
- **« Mettre en file » n'est pas proposé** quand une copie est choisie : une tâche en file se lance dans le projet.

## Signature Apple (16 décembre, pour la 0.3)

- **Certificat « Developer ID Application »** au nom d'Elouan, valable jusqu'au 15 janvier 2028, clé privée dans le trousseau de son Mac. Créé sur le site d'Apple : Xcode le refusait, voyant le compte comme « Admin » et non « titulaire ».
- **Mode renforcé (hardened runtime) sur toutes les fabrications signées**, Mirador Dev compris : ce qu'il refuse se voit avant une sortie. Une seule autorisation demandée, le micro (dictée), dans `apps/macos/Mirador.entitlements`.
- **Notarisation** par `scripts/release/notarize.sh`, dans le workflow « Paquets » : l'app, puis l'image disque, avant la signature de mise à jour de Sparkle, qui porte sur le fichier final. Accès par une clé API App Store Connect (rôle Developer), jamais par le mot de passe du compte.
- **Premier essai accepté** (16 décembre) : l'app signée, notarisée et agrafée est reconnue par macOS (« Notarized Developer ID »). Réponse d'Apple en 29 minutes ; le script attend jusqu'à 2 h par envoi.
- **Secrets GitHub attendus** : `MACOS_CERTIFICATE_P12`, `MACOS_CERTIFICATE_PASSWORD`, `NOTARY_KEY`, `NOTARY_KEY_ID`, `NOTARY_ISSUER_ID`. Sans eux (un fork), l'app reste signée ad hoc, comme avant.

## Largeur, résumé, plein écran (17 décembre, pour la 0.3.1)

- **Toutes les pages sur toute la largeur de la fenêtre**, sans plafond (demande d'Elouan) : le plafond de 1600 laissait, sur un grand écran, plus de marge à droite qu'à gauche. Même marge des deux côtés, sur Mac, Windows et Linux. Seuls un texte, un champ ou Réglages (un formulaire) gardent une largeur maximale. Règle dans `CLAUDE.md` ; une nouvelle page se regarde en très grand avec `MIRADOR_PREVIEWS_WIDTH=2200`.
- **Plein écran : le bouton de la barre latérale reste où macOS le met**, à droite de sa bande, avec un vide à sa gauche qu'Elouan trouve laid. Deux essais retirés le 17 décembre. Le bouton à gauche de la bande : « encore plus moche ». La liste montée jusqu'en haut, le bouton à gauche du titre : « pire », car en vrai plein écran macOS peint la bande de la barre d'outils, opaque, sur toute la largeur, et les deux premières lignes disparaissent dessous. Une fenêtre hors de l'écran ne montre pas cette bande : un essai du plein écran se juge en vrai plein écran, ou pas du tout. Piste restante : la barre d'outils masquée en plein écran, qui descend au survol du haut de l'écran. Leçon : `.navigationSplitViewColumnWidth` reste le dernier modificateur de la colonne ; un `.toolbar` posé après lui le masque, et la barre latérale tombe à 144 pt au lieu de 220.
- **Résumé d'une session en texte simple**, dans le cœur : sans `**`, accents graves, liens Markdown ni puce en tête (« **Fait** — » s'affichait tel quel dans la liste des sessions). `a < b` et `snake_case` restent tels quels.

## Réglages › Outils d'IA et vraies icônes (17 décembre, pour la 0.3.1)

- **Un onglet « Outils d'IA »**, après « Éditeurs » (demande d'Elouan : on ne voyait pas où se règle Codex ni quels outils Mirador gère). Il réunit Claude Code (outil, hooks, quotas), les règles de CLAUDE.md (« Suivi des tâches dans STATUS.md » sert à régler Claude, il va avec lui), Codex, puis « Autres outils ». « Intégrations » ne garde que Linear.
- **Chaque outil sur une ligne comme un éditeur** : l'icône de son app, « Installé » ou « Non installé », son dossier, ce que Mirador en fait. La détection est dans le cœur (`core/src/ai_tools.rs`) : la commande (`claude`, `codex`) dans le `PATH` ou les dossiers d'installation habituels, son dossier (`~/.claude`, `$CODEX_HOME` ou `~/.codex`), ou son app. L'icône de Claude Code est celle de l'app Claude quand elle est là.
- **« Afficher les sessions Codex »** (activé par défaut) : désactivé, le cœur ne lit plus le dossier de Codex et retire ses sessions de tout ce qu'il liste (vue d'ensemble, workspaces, chat, recherche). Elles reviennent quand on le réactive, avec ce que Codex a écrit entre-temps.
- **« À venir »**, et non « Pas encore » (demande d'Elouan) : Gemini CLI, GitHub Copilot CLI, Cursor CLI, OpenCode, grisés, sans réglage. La liste est dans le cœur, pour Windows et Linux aussi.
- **Les vraies icônes viennent des apps installées** (Launch Services), jamais d'un fichier du dépôt : aucun logo d'une autre société n'est livré. Sans l'app, les initiales. L'icône est redessinée en sRGB 8 bits : celles de macOS 26 peuvent être HDR, et un aperçu entier passait alors en espace HDR (image grisée).
- **Windows et Linux** gardent Claude Code dans « Intégrations » tant que leur interface n'a pas l'onglet : les deux phrases du cœur qui nomment l'onglet le disent selon le système.
- **Aperçus de Réglages** : la page y est mesurée comme dans sa vue défilante (hauteur propre de chaque ligne). Avant, le premier panneau était tassé dans les images, pas dans l'app.

## Champ de la nouvelle tâche : projet dans la barre, Mirador par défaut (17 décembre, pour la 0.3.1)

- **Le projet passe dans la barre du champ** (demande d'Elouan : les deux lignes sous le champ étaient laides). Un bouton après le micro montre le projet, « Sans workspace », ou « Projet à choisir » en orange quand c'est à l'utilisateur de choisir. Détecté ou choisi : dit dans l'aide du bouton seulement. Son menu : les projets proposés pour la demande, les autres, « Sans workspace » (son dossier à côté), puis « Dans une copie isolée », à cocher.
- **Copie isolée : une seule ligne sous le champ**, « Copie isolée de gdcom, depuis main », avec « Dans le projet » pour revenir. Le dossier reste un choix à la main : une copie décidée d'après la tâche est à discuter avec Elouan avant d'être construite.
- **« Lancer » démarre dans Mirador**, à chaque nouvelle tâche (demande d'Elouan : pourquoi passer par Cursor ?). Son menu ⌄ propose « Dans Mirador, sans éditeur » et « Dans Cursor », pour ce lancement seulement : le choix n'est pas gardé. Le réglage « Sessions sans éditeur (essai) » quitte Réglages › Éditeurs sur Mac et le cœur ne le vérifie plus ; il reste lu (valeur par défaut) pour Windows et Linux, où c'est encore un essai.
- **Une tâche en file se lance toujours dans Mirador**, sans choix d'éditeur sur la ligne de la file.
- **Quitter ou mettre à jour avec une session de Mirador au travail** (Claude travaille ou attend une réponse) : une question d'abord, une seule fois. Rien n'est répondu ni envoyé à la place de l'utilisateur ; la conversation se reprend ensuite, « Continuer dans Mirador » sur la session arrêtée ou « Reprendre dans Cursor ». Pas de question quand macOS ferme la session ou s'éteint.
- **Aperçus** : le menu ⌄ de « Lancer » (menu natif) et la fenêtre du bouton du projet ne se dessinent pas ; la liste du menu du projet est dessinée seule.
