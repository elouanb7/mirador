# État du projet — 9 décembre : chat fluide et « En cours » par session fusionnés
## En cours : « Continuer dans Mirador » (une session de Cursor reprise dans Mirador)
- [ ] Vérifier : reprise d'une session tenue par Cursor, et retour quand Cursor la reprend
- [ ] Cœur : lancer le vrai Claude Code avec `--resume` dans le terminal de Mirador
- [ ] Mac : bouton « Continuer dans Mirador », confirmation si Claude travaille avant « Reprendre dans Cursor »
- [ ] Tauri : même bouton
- [ ] Vérifications, aperçus, relance, docs, commit
## Fait récemment
- Réglages › Stockage (Mac et Tauri) : place prise par l'historique, les images du chat, le cache et les conversations de Claude Code, quand chacun se vide ; « Vider » pour les images et le cache.
- Envoi depuis le chat : texte indicatif de Claude Code ignoré, lien seul et titre de la fenêtre au lieu de 2,4 s d'attente fixe, Mirador repasse devant, fenêtre réduite remise dans le Dock, fenêtre fermée rouverte (temps de chaque étape dans le journal).
- Chat : les messages tapés pendant que Claude travaille (file d'attente) s'affichent ; accessibilité : nom du volet de macOS 27 et bouton « Ouvrir Réglages Système ».
- « En cours » par session : chaque section de STATUS.md est attribuée à la session qui l'écrit (migration 12) ; règle STATUS.md à ajouter dans ~/.claude/CLAUDE.md depuis le premier lancement ou Réglages › Intégrations (Mac et Tauri).
- Carte « Autorisation à donner dans Cursor » (commande, Ouvrir dans Cursor, option « Ramener l'éditeur ») ; écrans bloquants des sessions sans éditeur dans l'encoche ; Tauri : « Ouvrir » vers le chat.
- Plusieurs langues : français et anglais (Réglages › Général › Langue, « Système » par défaut), catalogue `core/locales/en.json` partagé par le cœur, le Mac et Tauri, test qui refuse un texte sans traduction ; vérifié : 527 tests Rust, 37 Tauri, clippy, builds Mac et Tauri, aperçus en anglais.
- Vérifié : tests Rust, clippy, i18n, build Mac, Tauri (clippy, tests, build, prettier).
## À valider par Elouan
- Réglages › Stockage : tailles plausibles, « Vider » (le cache garde la connexion à Linear) ; sous Windows et Linux, le vidage du cache efface aussi les petites préférences de la fenêtre.
- Envoi depuis le chat : durée, focus rendu à Mirador, fenêtre réduite puis fermée ; un mot laissé dans la zone de Claude doit bloquer ; un message en file apparaît dans le chat.
- Une autorisation pendant que des sous-agents travaillent : elle doit rester réglable depuis Mirador.
- Deux sessions qui écrivent le même STATUS.md : chaque « En cours » affiche sa session ; Réglages › Intégrations doit reconnaître ta règle actuelle.
- Barre du haut (page qui défile dessous, plein écran) ; renommer une session (clic droit) ; « Ramener l'éditeur » ; couleur d'accent du Mac.
- Langue : passer en English (en direct ; menus de macOS au relancement) et relire le ton ; restés en français exprès : consignes aux modèles, règle de CLAUDE.md, sections de STATUS.md.
## Prochaine étape
- Essai réel d'une session sans éditeur (écrans bloquants) ; Tauri sous Windows et Linux.
## Bloquants
- Pas de machine Windows ni Linux pour l'essai réel.
