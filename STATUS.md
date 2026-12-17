# État du projet — 17 décembre : 0.3.0 publiée, 0.3.1 en préparation
## En cours : publier la 0.3.0
- [x] Suivi, À relire, agents isolés, file de tâches et alertes, Codex en lecture seule ; contrôles passés, Mirador Dev installée
- [x] Certificat Apple et clé de notarisation ; premier essai accepté par Apple
- [x] Secrets GitHub enregistrés par Elouan ; GitHub reconnaît le certificat
- [x] Pull request #15 et étiquette `v0.3.0` : brouillon prêt, les trois paquets, app et image disque acceptées par Apple (exécution 49926686944)
- [x] Toutes les pages sur toute la largeur, sans plafond, même marge des deux côtés (règle dans `CLAUDE.md`) ; vérifié à 2200 pt, dans Mirador Dev, pas dans le brouillon de la 0.3.0
- [x] Brouillon vérifié (image disque et app notarisées, signature de mise à jour), pull request #15 fusionnée, 0.3.0 publiée le 17 décembre
- [ ] Mise à jour vers la 0.3.0 depuis l'app (Applications a la 0.2.2)
- [ ] Trier les branches et les worktrees : liste prête (18 branches déjà dans `main`, 4 worktrees d'agents déjà dans la 0.3), à décider avec Elouan
## En cours : préparer la 0.3.1
- [x] Résumé des sessions sans Markdown (`**Fait**`, accents graves, liens), dans le cœur
- [x] Plein écran : deux essais retirés (bouton à gauche ; liste montée, cachée en vrai sous la bande de la barre d'outils) ; retour à la 0.3.0, suite à décider avec Elouan
- [x] Contrôles : 807 tests Rust, clippy, app Mac
- [x] Carte de question à aperçus : réponses qui se chevauchaient sur une fenêtre large, corrigé (commit 68de289)
- [x] Réglages › Outils d'IA et vraies icônes (commit 6d2d90d), 811 tests Rust ; Mirador Dev réinstallée à 11:28, pull request #16 à jour
- [ ] Étiquette `v0.3.1` et publication après l'accord d'Elouan

## En cours : champ de la nouvelle tâche (projet dans la barre, lancer sans éditeur)
- [x] Projet dans la barre du champ (bouton « gdcom ⌄ » : projets proposés, autres, Sans workspace, copie isolée) ; plus de lignes sous le champ
- [x] « Lancer » avec un menu : Mirador sans éditeur par défaut, Cursor au choix ; fin de l'essai dans Réglages
- [x] Quitter ou relancer pour une mise à jour avec des sessions sans éditeur en cours : prévenir avant de les arrêter
- [x] Traductions, aperçus clair et sombre (large, étroit), contrôles
- [x] CLAUDE.md, README, `docs/decisions.md`
- [ ] Mirador Dev
- Copie isolée automatique : en attente de la décision d'Elouan

## Fait récemment
- 17 décembre, pour la 0.3.1 : Réglages › Outils d'IA (Claude Code, règles de CLAUDE.md, Codex masquable, outils « À venir ») et vraies icônes des apps ; carte de question qui ne se chevauche plus ; résumés sans Markdown.
- 17 décembre : 0.3.0 publiée (Mac notarisé, Windows, Linux) ; pages sur toute la largeur, règle dans `CLAUDE.md`.
- 16 décembre, dans la 0.3.0 : page « Suivi » (⌘4), page « À relire » (⌘5), tâches dans une copie isolée du projet, file de tâches par projet, alertes d'agent bloqué, sessions Codex en lecture seule, app signée et notarisée par Apple, annonce de mise à jour posée sur la liste. Détail dans `docs/decisions.md`.
- 0.2.0 et 0.2.1 le 14 décembre, 0.2.2 le 15, 0.2.3 le 16 (Linear aux couleurs de Linear, onglets et fenêtres de chat, signets, Mirador Dev, encoche détachée) ; mises à jour depuis l'app, sans fenêtre de Sparkle. Détail dans `docs/decisions.md`.
## À valider par Elouan
- **0.3.1 dans Mirador Dev** (« Relancer » d'abord) : champ de la nouvelle tâche (bouton du projet dans la barre, « Lancer dans Mirador » et son menu ⌄, ligne de la copie isolée, question en quittant avec une session au travail) ; Réglages › Outils d'IA (icônes, Codex masquable, « À venir ») et vraies icônes dans Éditeurs ; une question à aperçus dans « En attente » ; barre latérale revenue au haut de la 0.3.0 ; pages sur toute la largeur ; résumés sans `**`. **0.3** : annonce « Relancer » posée sur la liste ; « À relire » (vérifications, commentaire puis « Préparer le message », « Marquer comme relu ») ; « Suivi » (cocher, « Répondre », « Non publié », repli après 2 semaines).
- **Agents isolés, file et alertes** : « Dans une copie isolée » (Cursor puis Mirador), « Intégrer », « Supprimer ». À décider : recopier `.env` ; copie pour une issue Linear ou une tâche en file ; alertes sans son ni encoche ; tâche suivante même si une autre session tourne ; « Lancer dans Mirador » envoie tout de suite.
- **Codex** : l'installer et lancer une session. À décider : ses autorisations depuis l'encoche, le lancer depuis Mirador, ses limites de forfait.
- **Linear avec ta clé** (jamais essayé en vrai) et le chat : modèle ou effort puis un message à travers Cursor, « @ », onglets tirés et remis, signets, encoche tirée vers le bas.
## Prochaine étape
- Plein écran : décider avec Elouan (laisser comme macOS, ou barre d'outils masquée au survol). Onglet « Outils d'IA » et champ de la nouvelle tâche (projet dans la barre, « Lancer » avec menu, Mirador par défaut) sous Windows et Linux (Tauri). Une tâche en file se lance toujours dans Mirador : choix de l'éditeur sur la ligne de la file, si Elouan le veut. Plus tard : mode API, agent chef, nouvelles pages sous Windows et Linux, paquet Mac pour Intel, copie des clés de mise à jour hors du trousseau.
## Bloquants
- Pas de machine Windows ni Linux : leur mise à jour n'est vérifiée que sur les fichiers et les signatures, pas en vrai.
