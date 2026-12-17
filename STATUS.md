# État du projet — 17 décembre : 0.3.1 publiée, 0.3.2 en préparation
## En cours : publier la 0.3.0
- [x] Suivi, À relire, agents isolés, file de tâches et alertes, Codex en lecture seule ; contrôles passés, Mirador Dev installée
- [x] Certificat Apple et clé de notarisation ; premier essai accepté par Apple
- [x] Secrets GitHub enregistrés par Elouan ; GitHub reconnaît le certificat
- [x] Pull request #15 et étiquette `v0.3.0` : brouillon prêt, les trois paquets, app et image disque acceptées par Apple (exécution 49926686944)
- [x] Toutes les pages sur toute la largeur, sans plafond, même marge des deux côtés (règle dans `CLAUDE.md`) ; vérifié à 2200 pt, dans Mirador Dev, pas dans le brouillon de la 0.3.0
- [x] Brouillon vérifié (image disque et app notarisées, signature de mise à jour), pull request #15 fusionnée, 0.3.0 publiée le 17 décembre
- [ ] Mise à jour depuis l'app, de la 0.2.2 d'Applications à la 0.3.1
- [ ] Trier les branches et les worktrees : liste prête (18 branches déjà dans `main`, 4 worktrees d'agents déjà dans la 0.3), à décider avec Elouan
## En cours : 0.3.2, mises à jour et installateur (branche `version-0.3.2`, rien à publier pour l'instant)
- [x] Recherche toutes les heures, veille comptée (Mac, Windows, Linux), durée dans le cœur
- [x] Encadré de mise à jour refait (icône, « Nouveautés », barre de téléchargement), « Plus tard » pour le masquer
- [x] Point bleu sur Réglages (et « Général ») tant qu'une version attend
- [x] Textes, README, `docs/decisions.md` ; 813 tests Rust, app Tauri, app Mac
- [x] Mirador Dev réinstallée à 16:17 ; version passée en 0.3.2 (ca6c7f4)
- [x] Image disque soignée (dmgbuild : fond clair avec flèche, icônes placées) et liens « Télécharger » en tête des notes (992f0f5)
- [ ] Essai de l'image disque sur GitHub (Paquets à la main, exécution 50086866484)

## En cours : 0.3.2, des sessions qui survivent à Mirador (branche `hosted-daemon`, étape 1 de `docs/roadmap.md`)
- [x] Un processus de garde par session (`mirador-hook keeper`, `core/src/hosted/keeper.rs`) : terminal, écran, socket et fichier de la session dans `~/.mirador/kept`
- [x] Cœur : lancer par lui, s'y rattacher à l'ouverture, les fins survenues pendant la fermeture ; 5 tests de bout en bout (`hook/tests/keeper.rs`)
- [x] Mac : quitter garde les sessions, « Quitter et arrêter les sessions » (⌥⌘Q, en tenant ⌥ dans le menu Mirador)
- [x] Mac : une mise à jour garde les sessions (la relance passe par la sortie normale : AppUpdater inchangé)
- [x] Tauri (Linux) : le même comportement, « Quitter et arrêter les sessions » dans le menu de l'icône ; Windows inchangé
- [x] Tests (726 du cœur + 5 nouveaux), clippy, typage et format Tauri, textes et traductions, `docs/decisions.md`, README ; commit 1fc7c6e, `version-0.3.2` fusionnée dedans
- [x] Mirador Dev installée à 16:30 (avec `version-0.3.2` jusqu'à 992f0f5) ; son hook répond à `keeper`
- [x] Fusion dans `version-0.3.2` (faite le 17 décembre)
## Fait récemment
- 17 décembre : **0.3.1 publiée** (pull request #16, image disque et app notarisées, signature de mise à jour vérifiée) : champ de la nouvelle tâche (projet dans la barre, « Lancer dans Mirador » par défaut, l'éditeur et la copie isolée au menu ⌄, pièce jointe avant le projet) ; Réglages › Outils d'IA et vraies icônes ; carte de question corrigée ; résumés sans Markdown.
- 17 décembre : 0.3.0 publiée (Mac notarisé, Windows, Linux) ; pages sur toute la largeur, règle dans `CLAUDE.md`.
- 0.3.0 (Suivi, À relire, copies isolées, file de tâches, alertes, Codex en lecture seule, app notarisée) ; 0.2.0 à 0.2.3 du 14 au 16 décembre (Linear, onglets et fenêtres de chat, signets, Mirador Dev, encoche détachée, mises à jour sans fenêtre). Détail dans `docs/decisions.md`.
## À valider par Elouan
- **0.3.1 dans Mirador Dev** (« Relancer » d'abord) : champ de la nouvelle tâche (bouton du projet dans la barre, « Lancer dans Mirador » et son menu ⌄ : un éditeur avec son icône, « Lancer dans Kiro » qui ouvre bien Kiro, la copie isolée ; trombone, glisser et coller avant le choix du projet ; ligne de la copie isolée, question en quittant avec une session au travail) ; Réglages › Outils d'IA (icônes, Codex masquable, 12 outils « À venir ») et vraies icônes dans Éditeurs ; une question à aperçus dans « En attente » ; barre latérale revenue au haut de la 0.3.0 ; pages sur toute la largeur ; résumés sans `**`. **0.3** : annonce « Relancer » posée sur la liste ; « À relire » (vérifications, commentaire puis « Préparer le message », « Marquer comme relu ») ; « Suivi » (cocher, « Répondre », « Non publié », repli après 2 semaines).
- **Agents isolés, file et alertes** : « Dans une copie isolée » (menu ⌄ de « Lancer »), « Intégrer », « Supprimer ». À décider : copie automatique (celle de Mirador si une autre session tourne, ou `claude --worktree`) ; recopier `.env` ; copie pour une issue Linear ou une tâche en file ; alertes sans son ni encoche ; tâche suivante même si une autre session tourne ; « Lancer dans Mirador » envoie tout de suite.
- **0.3.2 dans Mirador Dev** : l'encadré de mise à jour refait (icône, « Nouveautés », « Plus tard ») et le point bleu sur Réglages, visibles quand une construction plus récente remplace celle qui tourne. **Image disque** : l'ouvrir depuis l'artefact « mirador-macOS » de l'exécution manuelle, en clair et en sombre. En option : Homebrew, ou un `.pkg` (certificat « Developer ID Installer » à créer). L'étape 1 de la feuille de route (sessions qui survivent à Mirador, autre session) entre aussi dans la 0.3.2.
- **Sessions qui survivent à Mirador** (Mirador Dev, puis lancer une session dans Mirador) : quitter Mirador Dev, la rouvrir, la session est là avec son écran ; « Relancer » sur une nouvelle construction de même ; ⌥⌘Q les arrête. À décider : garder les sessions en quittant (proposition retenue). À vérifier : un projet dans Documents ou le Bureau, Mirador fermé.
- **Codex** : l'installer et lancer une session. À décider : ses autorisations depuis l'encoche, le lancer depuis Mirador, ses limites de forfait.
- **Linear avec ta clé** (jamais essayé en vrai) et le chat : modèle ou effort puis un message à travers Cursor, « @ », onglets tirés et remis, signets, encoche tirée vers le bas.
## Prochaine étape
- Sous Windows et Linux (Tauri) : l'encadré de mise à jour refait et le point sur Réglages ; onglet « Outils d'IA » et champ de la nouvelle tâche (projet dans la barre, « Lancer » avec menu, Mirador par défaut, choix de l'éditeur et copie isolée : Tauri passe encore `None`). Une tâche en file se lance toujours dans Mirador : choix de l'éditeur sur la ligne de la file, si Elouan le veut. Les outils « À venir », un par un. Feuille de route après la 0.3.1 : `docs/roadmap.md`, pull request #17 à fusionner par Elouan (l'autre session commence l'étape 1, sessions qui survivent à Mirador). Plus tard : mode API, agent chef, nouvelles pages sous Windows et Linux, paquet Mac pour Intel, copie des clés de mise à jour hors du trousseau.
## Bloquants
- Pas de machine Windows ni Linux : leur mise à jour n'est vérifiée que sur les fichiers et les signatures, pas en vrai.
