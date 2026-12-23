# État du projet — 23 décembre : 0.3.1 publiée, 0.3.2 en préparation
## En cours : publier la 0.3.0
- [x] Suivi, À relire, agents isolés, file de tâches et alertes, Codex en lecture seule ; contrôles passés, Mirador Dev installée
- [x] Certificat Apple et clé de notarisation ; premier essai accepté par Apple
- [x] Secrets GitHub enregistrés par Elouan ; GitHub reconnaît le certificat
- [x] Pull request #15 et étiquette `v0.3.0` : brouillon prêt, les trois paquets, app et image disque acceptées par Apple (exécution 49926686944)
- [x] Toutes les pages sur toute la largeur, sans plafond, même marge des deux côtés (règle dans `CLAUDE.md`) ; vérifié à 2200 pt, dans Mirador Dev, pas dans le brouillon de la 0.3.0
- [x] Brouillon vérifié (image disque et app notarisées, signature de mise à jour), pull request #15 fusionnée, 0.3.0 publiée le 17 décembre
- [ ] Mise à jour depuis l'app, de la 0.2.2 d'Applications à la 0.3.1
- [ ] Trier les branches et les worktrees : liste prête (18 branches déjà dans `main`, 4 worktrees d'agents déjà dans la 0.3), à décider avec Elouan
## En cours : voir les agents et les tâches de fond d'une session (demande d'Elouan du 22 décembre)
- [x] Cœur : agents et commandes en arrière-plan lus dans ce que Claude Code écrit, leur état, leur sortie (branche `agents-and-tasks`)
- [x] Mac : la liste à côté de la conversation, le fil d'un agent, la sortie d'une commande
- [x] Windows et Linux : la même chose, vérifiée au banc
- [x] Contrôles, `docs/decisions.md`, README
- [ ] Fusion dans `version-0.3.2`, intégration continue, Mirador Dev
## Fait récemment
- 23 décembre, dans `version-0.3.2` (non publiée) : **« Agents et tâches »** à côté d'une conversation, sur Mac, Windows et Linux (demande d'Elouan). **Le fil du chat ne clignote plus** sur Mac (demande d'Elouan) : il devenait blanc jusqu'à 280 ms à l'ouverture d'un panneau ; un outil ouvert ne fait plus sauter la vue ; un contrôle filme ces gestes.
- 22 décembre, dans `version-0.3.2` : **documents joints à une session de Mirador** (demande d'Elouan) : trouvés même si Claude a changé de dossier, montrés par une pastille à leur nom ; les longs messages ne passent plus pour du texte collé ; un message qui n'est pas parti est signalé et reste dans le champ. **Alertes sous une ligne de session** rapprochées de leur ligne, « Ignorer » et « Lancer » alignés sur la dernière colonne. **Mode, modèle, effort et Ultracode changés pendant que Claude travaille**, dans une session lancée dans Mirador, sans jamais accorder une autorisation au passage (demande d'Elouan) ; l'effort gardé quand une session reprend ; pointeur texte sur les dernières lignes du champ ; page active en gris dans la barre latérale ; « Autorisations : Auto » à la place du cadenas ; majuscules aux descriptions des modes.
- 22 décembre : **Windows et Linux rattrapent le Mac** : nouvelle tâche, copies isolées, « À relire » et « Publier », « Suivi », file et alertes, Linear, Outils d'IA, mode API ; chemins Windows, consoles qui clignotaient, `.env` d'un sous-dossier oublié dans une copie. Un banc d'aperçus (`npm run bench`) vérifie ces écrans.
- 22 décembre : **mode API** (Anthropic, DeepSeek, Kimi, Meta, Z.ai ; les autres par OpenRouter) ; **outils d'IA mis à jour depuis Mirador**, outil par outil ; moins de textes et de « ? » ; listes de choix à nous ; « Nouvelle issue » Linear à droite ; barres de défilement fines ; tarifs d'Opus 5.6 et de Sonnet 5.6.
- 17 au 21 décembre, pour la 0.3.2 : sessions qui continuent quand Mirador quitte, terminal à côté de l'agent (Mac), Linear relié aux branches, de la copie à la pull request, modes d'autorisation, copies prêtes à travailler. **0.3.1 et 0.3.0 publiées** le 17 décembre. Détail dans `docs/decisions.md`.
## À valider par Elouan
- **En premier, dans Mirador Dev (« Relancer »)** : ouvrir et fermer « Images et liens » et « Modifications », en bas du fil puis remonté (⌥⌘↑), ouvrir un outil ; le bouton des agents et des tâches dans une session qui en a ; joindre un PDF à une session lancée dans Mirador, avec un message de plusieurs lignes ; dans une session lancée dans Mirador, pendant que Claude travaille, changer le mode, le modèle, l'effort, Ultracode (seul « Accès complet » attend la fin du tour) ; le pointeur sur la dernière ligne du champ ; la barre latérale.
- **Copies et publication** : un projet avec `pnpm-lock.yaml`, « Créer le réglage du projet », une tâche dans une copie (« Préparation : pnpm install », `.env`, `echo $PORT`), une commande qui échoue ; puis « À relire » › « Demander le texte à l'agent », « Commiter, pousser et ouvrir la pull request », « Fusionner », « Supprimer la copie ». L'ouverture et la fusion n'ont jamais été essayées sur le vrai GitHub.
- **Linear (avec ta clé)** : listes, propriétés d'une issue, Tableau puis Liste sur l'écran externe, « Nouvelle issue » (⌘↩) ; ajouter les outils de Linear à Claude Code, lancer une issue dans une copie et publier : la branche est celle de Linear, l'issue suit si l'intégration GitHub est installée dans ton workspace Linear.
- **Mode API et outils d'IA** : enregistrer une clé, choisir un de ses modèles au lancement (« · API »), vérifier le montant chez le fournisseur (aucune session payante n'a été lancée) ; « Mettre à jour » sur Cursor Agent, puis « Automatique » outil par outil (aucune vraie mise à jour lancée).
- **Terminal, éditeur, sessions qui survivent** : ⌃⌥T sous une conversation, y lancer un serveur, quitter puis rouvrir : il tourne encore ; ⌥⌘Q l'arrête ; la flèche d'une ligne de « À relire » ouvre Cursor dessus ; un projet dans Documents ou sur le Bureau, Mirador fermé.
- **Depuis la 0.3** : champ de la nouvelle tâche (menu ⌄, Kiro, trombone, glisser), « Suivi » (cocher, « Répondre », « Non publié »), « Intégrer », alertes sans son ni encoche, onglets tirés et remis, signets ; encadré de mise à jour refait ; image disque (artefact « mirador-macOS » de l'exécution 50102684607).
- **À décider** : étendre la nouvelle liste au reste de l'app (les menus natifs resteraient pour le clic droit et « ⋯ ») ; copie ou non pour une tâche en file ; pull request #17 (`docs/roadmap.md`) à fusionner ; Homebrew ou `.pkg` en option.
## Prochaine étape
- Publier la 0.3.2 quand Elouan le dit. Étape 6 de la feuille de route (Codex et les autres outils) : mise de côté par Elouan le 21 décembre.
- Terminal à côté de l'agent sous Windows et Linux : arrêté par Elouan, à reprendre s'il le veut. Les outils « À venir », un par un ; plus tard : agent chef, paquet Mac pour Intel, copie des clés de mise à jour hors du trousseau. À chaque nouvelle version de Claude Code : relancer `cargo test -p mirador-core --test live_change -- --ignored`.
## Bloquants
- Pas de machine Windows ni Linux : l'app et sa mise à jour n'y sont vérifiées que par les tests, le banc et les signatures, jamais en vrai.
