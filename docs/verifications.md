# Étape 1 : vérifications

Six questions à trancher avant d'écrire l'app. Pour chacune : la tester sur ce Mac, puis écrire sous « Réponse » ce qui marche, ce qui ne marche pas, et ce que ça change au cahier des charges.

Rien ici ne doit toucher durablement `~/.claude/settings.json` : pour tester un hook, utiliser un fichier `.claude/settings.local.json` dans un dossier de test jetable, ou demander l'accord avant toute modification globale (copie `.bak` d'abord).

Versions testées le 1er décembre 2026 : macOS 26.6.2 (Apple Silicon), Claude Code 2.1.333 (CLI et extension), Cursor 3.23.12.

Kit pour les tests à la main dans Cursor : `python3 scripts/verifs/hooks/make_workspace.py <mode>` crée un dossier jetable dans `$TMPDIR`, hors de tout dépôt git, avec un hook de test dans `.claude/settings.local.json`. Il affiche le dossier à ouvrir, le prompt à envoyer et le journal du hook. Modes : `allow`, `deny`, `always`, `slow`, `ask`, `absent`, `http`.

## 1. Le lien de l'extension dans Cursor

Le schéma documenté est `vscode://anthropic.claude-code/open?prompt=…&session=…`. Dans Cursor, tester `cursor://anthropic.claude-code/open?prompt=Bonjour` avec `open` depuis le terminal, Cursor ouvert sur un dossier.

- Le prompt arrive-t-il pré-rempli, sans être envoyé ?
- `session=<id>` reprend-il la bonne conversation ? Que se passe-t-il si l'onglet est déjà ouvert ?
- Quelle fenêtre reçoit le lien quand plusieurs fenêtres Cursor sont ouvertes ?

Réponse (code de l'extension lu ; test à la main restant) :

- Cursor déclare le schéma `cursor://` dans son `Info.plist`. L'extension enregistre un gestionnaire de liens qui traite le chemin `/open` avec deux paramètres : `prompt` et `session`.
- `prompt` remplit la zone de saisie sans l'envoyer, avec l'avis « Prompt from an external link. Review it before you send it. »
- Le prompt est refusé, avec un message d'erreur, au-delà de 5 000 caractères ou s'il contient des caractères de contrôle.
- Un prompt qui commence par `/` ouvre une confirmation, « Fill in a command from an external link? », qui montre le dossier.
- `session` doit être un identifiant valide, sinon le lien est ignoré sans message. Le lien ouvre ou ramène l'onglet de cette session.
- Si l'onglet de la session est déjà ouvert, un prompt joint est ignoré : « Session is already open. Your prompt was not applied — enter it manually. »
- Le gestionnaire agit dans la fenêtre qui reçoit le lien. Il ne choisit pas de dossier lui-même.

À tester à la main, avec deux fenêtres Cursor ouvertes sur deux dossiers :

1. `open "cursor://anthropic.claude-code/open?prompt=Bonjour"` : le prompt est-il pré-rempli, et dans quelle fenêtre ?
2. Mettre l'autre fenêtre devant, relancer : est-ce la fenêtre au premier plan qui reçoit le lien ?
3. `open "cursor://anthropic.claude-code/open?session=<id>"`, avec l'id d'une session passée de ce dossier (le nom d'un `.jsonl` de `~/.claude/projects/<dossier>/`). La conversation reprend-elle ? Relancer avec l'onglet déjà ouvert.

Ce que ça change :

- La barre de commande coupe à 5 000 caractères. Elle évite un prompt qui commence par `/`, ou prévient qu'une confirmation suivra.
- « Ouvrir dans Cursor » n'envoie que `session`, sans prompt.
- Le reste dépend du test de la fenêtre.

## 2. Format de décision de `PermissionRequest`

Lire la doc des hooks (https://code.claude.com/docs/en/hooks) et relever le JSON exact qu'un hook `PermissionRequest` doit écrire pour autoriser, refuser, et autoriser en ajoutant une règle permanente. Puis le vérifier avec un script de hook jetable qui autorise tout dans un dossier de test.

- La décision peut-elle porter une règle « toujours autoriser » ?
- Que voit l'utilisateur dans l'extension pendant que le hook attend ?
- Quel est le délai maximal du hook, et que se passe-t-il quand il expire ?

Réponse (testé en `claude -p` et en session interactive dans le terminal, dossiers jetables) :

Le hook reçoit sur son entrée standard : `session_id`, `transcript_path`, `cwd`, `permission_mode`, `hook_event_name`, `prompt_id`, `effort`, `scratchpad_dir`, `tool_name`, `tool_input` et `permission_suggestions`. Il n'y a pas de `tool_use_id`, contrairement à `PreToolUse`.

Les trois sorties vérifiées :

```json
{"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": {"behavior": "allow"}}}
{"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": {"behavior": "deny", "message": "Refusé depuis Mirador (test)."}}}
{"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": {"behavior": "allow", "updatedPermissions": [
  {"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": "perl -e 'print 6*7'"}], "behavior": "allow", "destination": "localSettings"}]}}}
```

- **Autoriser** : la commande s'exécute.
- **Refuser** : Claude reçoit le message mot pour mot et n'insiste pas.
- **Toujours autoriser** : oui, la décision peut porter la règle. Avec `destination: "localSettings"`, Claude Code l'écrit lui-même dans `<projet>/.claude/settings.local.json`, sous `permissions.allow`. La session suivante passe sans appeler le hook. La doc liste aussi `session`, `projectSettings` et `userSettings`.
- **Suggestions** : `permission_suggestions` contient la règle que le dialogue proposerait.
  - Pour une commande quelconque : `addRules` sur la commande exacte, en `localSettings`.
  - Pour une commande qui écrit dans le dossier : `addDirectories` et `setMode: acceptEdits`, pour la session.
  - Renvoyer la suggestion telle quelle fait la même chose que « Oui, et ne plus demander ».
- **Pendant que le hook attend** (dans le terminal) : Claude Code affiche son dialogue habituel en même temps (« Do you want to proceed? »), et la décision du hook le ferme.
  - Si l'utilisateur répond d'abord dans le terminal, la commande part tout de suite.
  - Le hook n'est pas tué : il tourne jusqu'au bout, et sa réponse tardive n'a aucun effet visible.
- **Délai** : 600 s par défaut pour les hooks `command` et `http`, réglable par hook (`"timeout": <secondes>`). La doc ne donne pas de maximum. À l'expiration, Claude Code arrête le hook et ignore sa sortie : pas de décision, la demande suit son cours normal. C'est documenté mais pas testé.
- Documenté, non testé : `updatedInput` (avec allow) remplace toute l'entrée de l'outil ; `interrupt: true` (avec deny) arrête Claude.
- En `claude -p`, le hook peut autoriser une demande qu'aucun dialogue n'aurait affichée.

À tester à la main dans Cursor :

1. Lancer `make_workspace.py slow`, ouvrir le dossier, envoyer le prompt affiché.
2. Pendant les 20 s d'attente : le dialogue de l'extension s'affiche-t-il ?
3. Répondre dans l'extension avant la fin : la commande part-elle ?
4. Refaire avec `allow`, `deny` et `always`.

Ce que ça change :

- « Toujours autoriser » passe par la décision. Mirador n'écrit jamais lui-même dans `~/.claude/settings.json`, donc le secours prévu (ajout à `permissions.allow`, avec une copie) disparaît. Le bouton renvoie la première suggestion de Claude Code, et son libellé suit sa portée : ce projet, ou cette session.
- Les règles « Toujours autorisé » des réglages vivent dans le `.claude/settings.local.json` de chaque projet, pas dans `settings.json`.
- Le risque « la demande n'apparaît pas dans Cursor pendant que le hook attend » est écarté dans le terminal. Il reste à confirmer dans l'extension.
- Nouveau besoin : une demande traitée dans l'éditeur doit quitter l'encoche. La fin du hook ne le signale pas, puisqu'il n'est pas tué. Ajouter `PostToolUse` et `PostToolUseFailure` aux hooks écoutés.
- Faute de `tool_use_id`, une demande se retrouve par `session_id`, `agent_id`, `tool_name` et `tool_input`.

## 3. Répondre aux questions de Claude depuis l'extérieur

Les apps d'encoche open source (Coder Island, licence MIT) répondent aux questions à choix. Lire leur code et trouver le mécanisme (hook `PreToolUse` sur `AskUserQuestion` avec une réponse renvoyée, ou autre). Le tester avec l'extension dans Cursor.

Réponse (code de Coder Island et de CodeIsland lu ; mécanisme testé dans le terminal) :

Un hook `PermissionRequest` avec le matcher `AskUserQuestion` autorise l'outil et remplit les réponses dans `updatedInput` :

```json
{"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": {"behavior": "allow", "updatedInput": {
  "questions": ["…les questions reçues, inchangées…"],
  "answers": {"Quelle couleur pour le bouton ?": "Gris"}}}}}
```

- **Format** : la clé est le texte exact de la question. La valeur est le libellé de l'option choisie, ou un texte libre. Pour un choix multiple, la doc joint les libellés par `", "`.
- **`questions`** : à garder dans `updatedInput`, car l'entrée est remplacée en entier.
- **Test dans le terminal** : Claude Code affiche « Answered Claude's questions · Quelle couleur pour le bouton ? → Gris · Allowed by PermissionRequest hook », et Claude reçoit « Gris ».
- **`PreToolUse`** : la doc des hooks décrit la même réponse avec `permissionDecision: "allow"` et `updatedInput`. `PermissionRequest` est préférable : le dialogue de l'éditeur reste affiché en parallèle (voir 2), alors que `PreToolUse` passe avant lui.
- **Mode `claude -p`** : l'outil `AskUserQuestion` n'est pas proposé à Claude, même avec un hook. On ne peut donc pas le tester sans session interactive.
- **Sources** :
  - [Coder Island](https://github.com/luokebi/coder-island) (`HookServer.swift`) : son README annonce la licence MIT, mais le dépôt n'a pas de fichier LICENSE. Il applique une seule réponse à toutes les questions.
  - [CodeIsland](https://github.com/wxtsky/CodeIsland) (MIT, avec fichier LICENSE) : même mécanisme, plusieurs questions, et « Passer » envoie un deny.
  - Claude Island (Apache-2.0) ne répond pas aux questions.
  - Aucune des trois n'affirme que la réponse marche dans l'extension VS Code ou Cursor.
- **Piège** (CodeIsland, issue #340) : les sous-agents envoient leurs événements sous le `session_id` du parent. Il faut distinguer par `agent_id`.

À tester à la main dans Cursor : lancer `make_workspace.py ask` et envoyer le prompt affiché. Claude doit redire « Gris » sans clic de ta part. Ce test décide entre la réponse depuis l'encoche et la parade « un clic ouvre la conversation ».

Ce que ça change :

- Dans le tableau des hooks, « PreToolUse sur AskUserQuestion » devient « PermissionRequest sur AskUserQuestion ». Un seul hook bloquant sert ainsi aux deux usages.
- La section « Questions de Claude » peut fixer le format ci-dessus.

## 4. Hook quand Mirador est fermé

- Hook `command` : un script qui tente de joindre un socket absent et sort tout de suite. Vérifier qu'il n'ajoute aucun délai perceptible et que la demande s'affiche normalement dans Cursor.
- Hook `http` vers `localhost` sans serveur : que fait Claude Code (délai, erreur affichée, demande normale) ? Le type `http` n'est retenu que s'il se comporte aussi proprement.

Réponse (testé en `claude -p` et en session interactive dans le terminal) :

- **Hook `command`, socket absent** : le hook sort en 18 ms (médiane de 10 essais avec un script Python) et en 7 ms avec `nc -U`. Un binaire Rust fera mieux.
  - Aucun délai perceptible : la session dure autant qu'avec un hook qui autorise.
  - Le dialogue habituel s'affiche, sans message d'erreur.
  - L'objectif du cahier (moins de 100 ms) est tenu.
- **Hook `http` vers `127.0.0.1:59997`, sans serveur** : la connexion refusée compte comme une erreur non bloquante.
  - Dans le terminal, le dialogue s'affiche normalement, sans message d'erreur à l'écran.
  - En `-p`, le résultat est le même que sans hook, sans délai mesurable.
  - La doc annonce un avis « hook error » dans le transcript (vue détaillée).
- **Choix** : les deux types se comportent proprement. Recommandation : garder `command` et le socket, pour trois raisons.
  - Le socket, en 0600, n'est accessible qu'à l'utilisateur, alors qu'un port local est joignable par tout processus de la machine.
  - Il n'y a pas de port à réserver.
  - Le principe est le même sous Windows, avec un pipe nommé.
  - `http` reste un secours si le binaire pose problème (signature, quarantaine).

À tester à la main dans Cursor : lancer `make_workspace.py absent`, puis `make_workspace.py http`. La demande s'affiche-t-elle dans l'extension sans délai ni message d'erreur ?

Ce que ça change : rien, le cahier est confirmé.

## 5. Les récents de Cursor

Lire `~/Library/Application Support/Cursor/User/globalStorage/state.vscdb` (SQLite) en lecture seule, sur une copie : table `ItemTable`, clé `history.recentlyOpenedPathsList`. Script prêt : `scripts/verifs/recents.py`.

- La clé existe-t-elle dans Cursor ? Combien d'entrées, quel format (dossiers, `.code-workspace`, distants) ?
- Mêmes questions pour `~/.claude/projects/` et la clé `projects` de `~/.claude.json`.

Réponse (lancé sur ce Mac avec `scripts/verifs/recents.py`) :

- **Cursor** : la clé existe. Sa valeur est `{"entries": [...]}`, avec 60 entrées, la plus récente en premier (la première est le dossier ouvert à l'instant) :
  - 36 dossiers (`folderUri`, en `file://…`) ;
  - 5 fichiers `.code-workspace` (`workspace.configPath` et `workspace.id`, plus un `label` sur deux d'entre eux) ;
  - 19 fichiers isolés (`fileUri`), à ignorer ;
  - aucune entrée distante sur ce Mac.
- **Secours** : `User/workspaceStorage/` contient 67 dossiers.
- **VS Code** n'est pas installé sur ce Mac. Le script gère l'absence de base.
- **`~/.claude/projects/`** : 18 dossiers. Leur nom est le chemin dont chaque caractère non alphanumérique devient `-`, donc on ne peut pas le relire sans ambiguïté. Le vrai chemin est dans le champ `cwd` de chaque ligne des transcripts `.jsonl`, à côté de `sessionId`, `gitBranch`, `version` et `entrypoint`.
- **`~/.claude.json`, clé `projects`** : 25 chemins absolus.
  - Chaque entrée porte `lastSessionId`, `lastCost`, `lastDuration`, `hasTrustDialogAccepted`, `allowedTools`… mais aucune date.
  - La liste contient aussi le dossier personnel, des dossiers parents (`~/Code`) et les dossiers temporaires des sessions de test.
- **`entrypoint`** vaut `claude-vscode` pour une session de l'extension et `cli` pour le terminal (38 et 2 sur les 40 derniers transcripts). Mirador sait ainsi où rouvrir une session.

Ce que ça change :

- La détection ignore les `fileUri`, les chemins disparus, les dossiers temporaires, le dossier personnel et tout dossier qui contient d'autres workspaces.
- Les chemins de Claude Code se lisent dans `~/.claude.json` et dans le `cwd` des transcripts, jamais dans le nom des dossiers de `~/.claude/projects/`.
- L'ordre par dernière ouverture vient de Cursor. Pour Claude Code, il vient de la date de modification du dernier transcript.

## 6. Le modèle d'Apple

Vérifier dans un petit programme Swift (ou un `#Playground` Xcode) que `SystemLanguageModel.default.availability` est `.available` sur ce Mac, puis demander de choisir un workspace dans une liste de 5 avec une sortie `@Generable`. Noter le temps de réponse.

Réponse (Swift 6.3.2 et SDK macOS 26.5 des Command Line Tools ; script `scripts/verifs/apple_model.swift`) :

- **Disponibilité** : `SystemLanguageModel.default.availability` vaut `.available` sur ce Mac.
- **`@Generable` ne compile pas ici** : le plugin de macros `FoundationModelsMacros` n'est livré qu'avec Xcode 26, et le Xcode installé est en 16.2 (SDK macOS 15.2).
- **Test fait avec `DynamicGenerationSchema`** : c'est la même génération guidée, construite à l'exécution. C'est de toute façon la bonne voie, puisque la liste des workspaces n'est connue qu'à l'exécution. `anyOf` contraint la sortie à un identifiant de la liste, et le modèle l'a toujours respecté.
- **Temps** : 1 à 2 s pour le premier appel, puis 0,4 s. Comptez 0,6 à 1 s quand le schéma demande une raison.
- **Justesse**, sur 5 projets fictifs et 5 demandes, en deux passes :
  - 2 à 3 bonnes réponses sur 5 avec `{ workspace, confiance }` ;
  - 4 à 5 sur 5 quand le schéma demande d'abord une phrase de raison.
- **Confiance** : elle vaut 0,7 à 1 et tourne toujours autour de 0,9, même quand le choix est faux.

Ce que ça change :

- Il faut installer Xcode 26 avant l'étape 3 (app SwiftUI pour macOS 26). C'est bloquant pour l'app, pas pour l'étape 2.
- La sortie devient `{ raison, workspace }` : la raison d'abord, puis l'identifiant contraint par `anyOf`. Le cahier dit `@Generable` : écrire `DynamicGenerationSchema` à la place.
- La confiance du modèle ne sert à rien. La présélection vient de l'accord entre les mots-clés et le modèle (et de l'apprentissage). Sinon, trois pastilles sans choix.

## Mode auto (décembre 2026)

Question d'Elouan : en mode auto, l'encoche montre-t-elle des demandes que Claude Code valide seul ?

- Doc des hooks : « PermissionRequest hooks run only when Claude Code is about to ask you for permission ». Elle ne dit rien de l'ordre entre le hook et le classifieur du mode auto.
- Essai dans le terminal (Claude Code 2.1.333, `--permission-mode auto`, dossier jetable, hooks qui notent sans décider) : quatre commandes (`mkdir`, `date >`, `curl`, `rm -rf`) validées par le mode auto. `PreToolUse` et `PostToolUse` arrivent, `PermissionRequest` jamais. Le hook reçoit `permission_mode: "auto"`.
- Pas vérifié : l'extension dans Cursor, qui passe par l'Agent SDK (« the hooks run alongside your host, and whichever decides first applies »). D'où le délai d'affichage de 3 s en mode auto (voir `decisions.md`).


## Ligne d'état et usage du forfait (décembre 2026)

Question : comment Mirador peut-il connaître l'usage du forfait (fenêtre de 5 h, semaine) sans sortir des voies documentées ?

- **Doc de la ligne d'état** (code.claude.com/docs/en/statusline.md) : la commande `statusLine` reçoit un JSON sur son entrée standard.
  - `rate_limits.five_hour.used_percentage` et `rate_limits.seven_day.used_percentage` : de 0 à 100.
  - `.resets_at` : heure de reprise, en secondes Unix.
  - Présent seulement pour les abonnés Pro, Max et Ultra de claude.ai, et seulement après la première réponse de l'API.
  - Chaque fenêtre peut manquer. Claude Code retire une fenêtre une fois son `resets_at` passé.
- **Interdit** : lire le jeton OAuth du trousseau pour interroger Anthropic (conditions d'Anthropic).
- **Vérifié dans le Claude Code livré avec l'extension** (2.1.336, binaire lu sans l'exécuter) : l'entrée de la ligne d'état est construite avec `rate_limits: {five_hour: {used_percentage, resets_at}, seven_day: {…}}`, plus `spend_limit` pour les passerelles. C'est conforme à la doc.
- **L'extension de Cursor** (2.1.336, `extension.js` et `webview/index.js` lus) :
  - aucun code ne lance la commande `statusLine` ; le mot n'y apparaît que dans le schéma des réglages ;
  - la vue n'affiche que les lignes d'état des plugins ;
  - pour son propre panneau d'usage, l'extension lit l'événement `rate_limit_event` (`rate_limit_info.unifiedWindows`) du flux de l'Agent SDK, qui ne passe pas par Mirador.
  - Inconnu : si le Claude Code lancé par l'extension (mode SDK) exécute la ligne d'état. Probablement pas, la ligne d'état étant un élément de l'interface du terminal.
  - Conséquence : l'usage n'arrivera sans doute que des sessions du terminal.
- **Testé** : `mirador-hook statusline` avec une entrée de synthèse (Mirador fermé : la ligne s'affiche quand même ; Mirador lancé : l'usage arrive ; ligne d'état d'avant lancée avec la même entrée), et la pose et le retrait de `statusLine` sur des fichiers temporaires.
- **Pas testé** : une vraie session. `~/.claude/settings.json` n'a pas été touché.

À tester à la main, après « Connecter Claude Code » :

1. Dans un terminal, lancer `claude` dans un dossier de test et envoyer un message.
2. La ligne d'état affiche-t-elle « 5 h … % · semaine … % » ?
3. `mirador usage`, ou la fenêtre de Mirador : l'usage est-il relevé ?
4. Refaire dans l'extension de Cursor : l'usage arrive-t-il aussi ?
