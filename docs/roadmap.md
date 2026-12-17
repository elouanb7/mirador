# Feuille de route : tout piloter depuis Mirador

*17 décembre 2026. Suite de la 0.3, d'après les décisions d'Elouan du 16 et du 17 décembre. Rien n'est codé, sauf ce qui est marqué « déjà là ». Une étape par session, dans l'ordre, chacune finie et vérifiée avant la suivante.*

## Résumé

- **Le but** : qu'Elouan pilote ses projets depuis Mirador seul. Cursor reste à un clic, pour corriger à la main ou lire le code en détail. L'encoche reste au centre : c'est elle qui fait remonter ce qui attend.
- **Déjà là** (0.3.0 publiée, 0.3.1 fusionnée dans `main`) : « Lancer » démarre dans Mirador sur Mac, Cursor reste dans son menu ; « Continuer dans Mirador » et « Reprendre dans Cursor » ; copies isolées sur clic ; « À relire » avec commentaires sur une ligne ; « Suivi » avec les pull requests ; file de tâches ; alertes ; Codex en lecture seule ; Réglages › Outils d'IA.
- **Ce qui manque, en sept étapes** : des sessions qui survivent à Mirador, les modes d'autorisation (dont l'accès complet, dès que la règle est validée), des copies prêtes à travailler, le chemin de la copie à la pull request, Linear relié aux branches, Codex et les autres outils en entier, un terminal par session.
- **Les règles ne changent pas sans Elouan** : rien n'est envoyé, autorisé, créé, poussé ni fusionné sans clic. L'accès complet est un mode que l'utilisateur choisit au lancement ; la règle de `CLAUDE.md` est à réécrire avec son accord avant d'être codée.

## Où en est Mirador (17 décembre)

| Sujet | Déjà là | Manque |
|---|---|---|
| Où tourne la session | dans Mirador par défaut sur Mac (0.3.1), Cursor au choix | des sessions qui survivent à une mise à jour de Mirador |
| Copies isolées | sur clic, branche `mirador/<tâche>`, fusion locale | préparation, `.env`, ports, Windows |
| Ce qui attend | encoche, alertes d'agent bloqué | — |
| Autorisations | toujours sur clic, règles « Toujours autorisé » | un mode par session, dont l'accès complet |
| Relecture | « À relire » : vérifications prouvées, modifications de la conversation, commentaires sur une ligne | le diff git de la copie |
| Pull requests | lues dans « Suivi » (état, vérifications) | commit, push, création et fusion sur clic |
| Linear | tableau par état, glisser, lancer une issue (Mac) | branche Linear, création, priorité, recherche, Windows et Linux |
| Agents | Claude Code ; Codex en lecture seule | Codex en entier, puis les outils « À venir » |
| Terminal | non ; sessions arrêtées en quittant (question avant) | un terminal par session ou par copie |
| Téléphone | non | V2 au plus tôt |

## Décisions d'Elouan

- **16 décembre** : tous les outils d'IA, pas seulement Claude Code ; plusieurs agents sur un projet, chacun dans sa copie ; un agent chef et un mode API plus tard, pas sans son accord.
- **17 décembre** :
  - l'éditeur devient facultatif : tout piloter depuis Mirador, avec un passage facile vers Cursor ;
  - les agents isolés, « absolument » ;
  - un mode accès complet en plus du mode supervisé : les deux coexistent ;
  - la relecture va jusqu'à la pull request : diff, commit, push, vérifications, fusion ;
  - aller plus loin avec Linear ;
  - le téléphone en V2 au plus tôt, pas exclu ;
  - l'encoche est une vraie valeur ajoutée, elle reste au centre.

## Étapes

Une étape par session, dans cet ordre. L'étape 2 attend la nouvelle règle de `CLAUDE.md` : tant qu'Elouan ne l'a pas validée, on passe à l'étape 3 sans attendre, et on y revient ensuite. Les autres étapes ne touchent à aucune règle. Même en accès complet, une demande qui arrive dans l'encoche reste à cliquer.

### 1. Des sessions qui survivent à Mirador

- **Pourquoi d'abord** : depuis la 0.3.1, « Lancer dans Mirador » est le lancement par défaut. Chaque fois que Mirador quitte ou se met à jour, ces sessions s'arrêtent ; Mirador pose la question, puis on les continue dans Mirador ou on les reprend dans Cursor. Utilisé tous les jours, c'est le vrai manque.
- **Un processus de fond garde les pseudo-terminaux** (portable-pty et vt100, déjà dans le cœur) et l'historique récent de chaque session. Il parle à l'app par un socket local ; un petit fichier dit quelles sessions il tient, pour que Mirador s'y rattache à son ouverture. Une mise à jour de ce processus lui-même passe les terminaux ouverts au suivant.
- **Proposition** : quitter Mirador garde les sessions ; « Quitter et arrêter les sessions », à part, les arrête après la question d'aujourd'hui.
- **Windows et Linux** : le même processus, puisqu'il est dans le cœur.
- **Risques à couvrir** : un processus de fond qui gèle ou meurt sans le dire ; une mise à jour qui perd des sessions ou laisse des processus orphelins.
- **Fini quand** : une mise à jour de Mirador ne coupe aucune session, et chaque conversation reprend là où elle en était.

### 2. Modes d'autorisation, dont l'accès complet

- **Avant de coder** : réécrire la règle de `CLAUDE.md` avec l'accord d'Elouan. Proposition : « Mirador ne répond jamais à une demande d'autorisation sans clic. Le mode d'autorisation d'une session, du supervisé à l'accès complet, est choisi par l'utilisateur au lancement et transmis à l'agent ; Mirador ne l'élargit jamais de lui-même. »
- **Au lancement**, dans le menu de « Lancer » : Supervisé (par défaut), Accepter les modifications, Auto, Accès complet. Ce sont les modes de Claude Code lui-même (`default`, `acceptEdits`, `auto`, `bypassPermissions`), passés par son option `--permission-mode` (à revérifier sur la version installée). Mirador ne répond toujours à rien à sa place.
- **Visible partout** : un badge sur la session, dans l'encoche, le chat et les listes. Changer de mode en cours de route se fait sur clic seulement.
- **Accès complet** : choisi session par session, jamais gardé comme défaut. Il est proposé d'abord dans une copie isolée, avec une phrase claire : la copie protège les fichiers des autres tâches, pas le reste du Mac.
- **Sessions ouvertes dans Cursor** : le mode se règle dans l'extension ; Mirador le montre seulement.
- **Codex** : ses propres réglages (politique d'approbation, bac à sable) quand Mirador saura le lancer (étape 6).
- **Risques à couvrir** : un mode que l'outil ignore ; les demandes d'un sous-agent, que l'encoche doit voir aussi.
- **Fini quand** : une session lancée en accès complet travaille sans demande, son badge se voit partout, et l'encoche montre encore ses questions et la fin de son travail.

### 3. Des copies prêtes à travailler

- **Préparation** : à la création d'une copie, un script du projet installe ce qu'il faut. Les fichiers ignorés choisis (`.env` et autres, à décider) sont recopiés. Les scripts reçoivent le chemin du dépôt, celui de la copie, le nom de la tâche et un port libre.
- **Réglage du projet** : un fichier à trois niveaux, le projet (commité), le local (non commité) et le personnel (hors du dépôt).
- **Attendre la préparation** : la demande ne part à l'agent qu'une fois le script fini ; un échec du script se voit sur la copie.
- **Nettoyage** : un script de fin à la suppression. Mirador n'efface jamais hors de son dossier de copies, et le travail non commité reste protégé comme aujourd'hui.
- **Ports** : une plage réservée par copie, libérée au nettoyage, pour lancer deux serveurs de développement côte à côte.
- **Quand proposer une copie** (à décider) : garder la copie de Mirador, proposée dès qu'une autre session travaille déjà dans le projet, ou la laisser à Claude Code (`claude --worktree`). Rien n'est construit sans la décision d'Elouan.
- **Windows** : les copies, une fois le problème des chemins `\\?\C:\…` réglé.
- **Risques à couvrir** : trop de processus git avec beaucoup de copies ; des copies oubliées au nettoyage ; une copie privée du contexte du projet (`CLAUDE.md`, réglages locaux) ; une mauvaise branche de départ.
- **Fini quand** : une copie neuve d'un projet réel démarre ses tests et son serveur sans rien faire à la main.

### 4. De la copie à la pull request

- **Le diff git** de la copie contre sa branche de départ (depuis `git merge-base`), sur « À relire », en plus des modifications de la conversation. Il voit aussi ce qu'un script ou un sous-agent a changé.
- **Commit** : message proposé et modifiable, parti sur clic. **Push**, puis **pull request** par `gh` : titre et texte proposés, rien ne part sans clic. Qui propose le texte reste à décider. Un seul geste peut enchaîner commit, push et pull request, avec la progression et la sortie des hooks git à l'écran.
- **Vérifications et fusion** : « Suivi » lit déjà l'état (`statusCheckRollup` de GitHub) ; il gagne « Fusionner » sur clic. La suppression de la copie est ensuite proposée.
- **« Intégrer »** reste pour qui fusionne en local, sans pull request.
- **Fini quand** : une tâche va de la copie à une pull request fusionnée sans ouvrir de terminal ni de navigateur.

### 5. Linear relié aux branches

- **Lancer une issue dans une copie** (à décider : une copie pour une issue Linear ou une tâche en file) sur la branche que propose Linear (`branchName`, déjà lue par le cœur, jamais utilisée). Avec l'intégration GitHub de Linear, l'issue se relie seule à la pull request et passe « In Review » puis « Done ».
- **Créer une issue** depuis Mirador (`issueCreate`) : depuis un « À valider », une alerte, un commentaire de relecture, ou à la main. Changer la priorité et la personne assignée (`issueUpdate`). Ajouter une recherche.
- **Issues assignées à l'utilisateur** : proposées dans la file ou l'encoche, lancées sur clic. Mirador relit Linear, comme aujourd'hui, et ne lance jamais un agent seul sur un événement.
- **Outils Linear pour l'agent** : proposer le serveur MCP de Linear (installé par l'utilisateur, jamais écrit dans `~/.claude` sans son accord).
- **Windows et Linux** : la page Linear, absente de Tauri.
- **Fini quand** : une issue lancée depuis Mirador finit en « Done » quand sa pull request est fusionnée, sans passer par Linear.

### 6. Codex et les autres outils, en entier

- **Codex** : le lancer depuis Mirador, ses demandes d'autorisation dans l'encoche, ses alertes, son forfait. Deux voies à comparer avant de coder :
  - ses hooks (`~/.codex/hooks.json`, approuvés par l'utilisateur avec `/hooks`) ;
  - son protocole app-server (JSON-RPC sur l'entrée et la sortie standard : `initialize`, `thread/start`, `turn/start`). Les autorisations y arrivent comme des demandes (`item/commandExecution/requestApproval`, `item/fileChange/requestApproval`…), avec quatre réponses : `accept`, `acceptForSession`, `decline`, `cancel`. Cela va avec l'encoche, si chaque `turn/start` vient d'un message tapé et chaque réponse d'un clic.
- **Puis les 12 outils « À venir »** de Réglages › Outils d'IA (OpenCode, Gemini CLI, Cursor Agent, GitHub Copilot CLI, Mistral Vibe, Kimi Code, Grok CLI, Hermes, Muse Code, Devin, fx, Antigravity), un par un, chacun dans son module du cœur. Pour chacun, trouver d'abord comment connaître son état : des hooks au format de Claude Code (Gemini, Grok, Devin), un greffon (OpenCode), une extension. Étudier aussi ACP, un protocole commun à plusieurs agents ; à vérifier : l'adaptateur ACP de Claude Code passerait par l'Agent SDK, ce qui le réserverait aux autres outils.
- **Fini quand** : une tâche Codex se lance, demande une autorisation dans l'encoche, et se relit sur « À relire » comme une tâche Claude.

### 7. Un terminal par session, et Cursor au bon endroit

- **Un terminal par session ou par copie**, pour lancer un serveur ou des tests à la main.
- **« Ouvrir dans Cursor » au bon endroit** : le fichier et la ligne, depuis le diff de « À relire ».
- **Fini quand** : depuis « À relire », un clic ouvre Cursor sur la ligne voulue, et un serveur lancé à la main dans le terminal d'une copie tourne à côté de l'agent.

### Plus tard

- **Le téléphone** (V2 au plus tôt) : suivre et répondre depuis le téléphone. Il faut une liaison entre le téléphone et le Mac : réseau local, Tailscale ou un relais.
- **Mode API et agent chef**, avec l'accord d'Elouan.
- **Windows et Linux** (déjà dans la « Prochaine étape » de `STATUS.md`) : l'onglet Outils d'IA, le nouveau champ et les pages de la 0.3 dans Tauri ; le paquet Mac pour Intel.

### Idées à garder

Pas encore placées dans une étape, notées pour ne pas les perdre :

- **Un bouton « Lancer le projet »** par copie : la commande de développement du projet (lue dans le fichier de réglage de l'étape 3), dans le terminal de la copie.
- **Le badge du Dock et un son** quand une session attend, en plus de l'encoche, au choix dans les réglages.
- **Mettre de côté le travail non commité** dans une référence git avant de supprimer une copie, pour pouvoir le retrouver.
- **Proposer de supprimer les vieilles copies** : fusionnées, ou sans activité depuis N jours, sur clic.
- **Linear** : des vues enregistrées, et des filtres (équipe, projet, label, état) pour choisir quelles issues assignées sont proposées.
- **Les sessions lancées ailleurs** : une session Claude Code ouverte dans un terminal ou dans une autre app passe déjà par les hooks ; vérifier qu'elle apparaît bien dans Mirador, et le dire dans le README.
- **Le README** : écrire le parti pris de Mirador, l'humain reste dans la boucle et cette boucle coûte peu.

## Ce que Mirador ne fait pas

- **Lancer un agent sur un événement** (Linear, GitHub, Slack) sans clic : contraire à la règle « Mirador ne fait jamais travailler Claude de lui-même ». Mirador propose, l'utilisateur lance.
- **L'accès complet par défaut** : c'est un choix par session.
- **Répondre seul à une autorisation** : l'accès complet se règle dans l'outil au lancement, et toute demande qui arrive quand même passe par un clic.
- **Piloter Claude par l'Agent SDK** : Mirador lance le vrai Claude Code interactif.
- **Écrire dans la configuration globale d'un outil sans demander** : seulement avec l'accord de l'utilisateur, après une copie de sauvegarde.
- **Des fonctions payantes** : Linear, le téléphone et l'accès à distance restent gratuits.

## À décider par Elouan

- **Quitter Mirador** (étape 1) : garder les sessions, avec « Quitter et arrêter les sessions » à part, ou les arrêter comme aujourd'hui.
- **La règle d'autorisation de `CLAUDE.md`** (étape 2), avant tout code de l'accès complet.
- **La copie isolée d'office** (étape 3) : celle de Mirador, avec la règle « une autre session tourne déjà dans ce projet », ou celle de Claude Code (`claude --worktree`).
- **Les fichiers ignorés à recopier** dans une copie : `.env` seulement, ou une liste par projet (étape 3).
- **Qui propose le texte du commit et de la pull request** (étape 4) : l'agent de la session, Haiku (une nouvelle exception, à accepter ou non), ou l'utilisateur seul.
- **Une copie pour une issue Linear ou une tâche en file** (étapes 3 et 5).
- **Codex** (étape 6) : ses autorisations depuis l'encoche (hooks ou protocole app-server), le lancer depuis Mirador, ses limites de forfait.
- **Les alertes** : aujourd'hui sans son ni encoche ; à garder ainsi ou non.
- **Le plein écran** : barre d'outils masquée, qui descend au survol, ou laisser comme macOS.

## Sources

- `docs/decisions.md` (0.3.0 et 0.3.1), `STATUS.md`.
