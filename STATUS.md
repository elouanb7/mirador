# État du projet — 9 décembre : chat fluide et « En cours » par session fusionnés
## Fait récemment
- « Continuer dans Mirador » (Mac et Tauri) : une conversation de Cursor passe dans Mirador (`claude --resume`, même conversation) ; l'onglet de Cursor au repos est arrêté proprement, refus si Claude y travaille ou si un terminal la tient ; Mirador lâche la sienne si Cursor la rouvre ; confirmation avant « Reprendre dans Cursor » pendant que Claude travaille.
- Réglages › Stockage (Mac et Tauri) : place prise par l'historique, les images du chat, le cache et les conversations de Claude Code, quand chacun se vide ; « Vider » pour les images et le cache.
- Envoi depuis le chat : texte indicatif de Claude Code ignoré, lien seul et titre de la fenêtre au lieu de 2,4 s d'attente fixe, Mirador repasse devant, fenêtre réduite remise dans le Dock, fenêtre fermée rouverte (temps de chaque étape dans le journal).
- Chat : les messages tapés pendant que Claude travaille (file d'attente) s'affichent ; accessibilité : nom du volet de macOS 27 et bouton « Ouvrir Réglages Système ».
- « En cours » par session : chaque section de STATUS.md est attribuée à la session qui l'écrit (migration 12) ; règle STATUS.md à ajouter dans ~/.claude/CLAUDE.md depuis le premier lancement ou Réglages › Intégrations (Mac et Tauri).
- Plusieurs langues : français et anglais (Réglages › Général › Langue, « Système » par défaut), catalogue `core/locales/en.json` partagé par le cœur, le Mac et Tauri, test qui refuse un texte sans traduction ; vérifié : 527 tests Rust, 37 Tauri, clippy, builds Mac et Tauri, aperçus en anglais.
- Vérifié : tests Rust, clippy, i18n, build Mac, Tauri (clippy, tests, build, prettier).
## À valider par Elouan
- « Continuer dans Mirador » : activer Réglages › Éditeurs › « Sessions sans éditeur (essai) », puis dans le chat d'une session de Cursor au repos ; ce que montre l'onglet de Cursor ensuite ; « Reprendre dans Cursor » ; « Open here anyway » dans Cursor doit faire lâcher Mirador.
- Réglages › Stockage : tailles plausibles, « Vider » (le cache garde la connexion à Linear) ; sous Windows et Linux, le vidage du cache efface aussi les petites préférences de la fenêtre.
- Envoi depuis le chat : durée, focus rendu à Mirador, fenêtre réduite puis fermée ; un mot laissé dans la zone de Claude doit bloquer ; un message en file apparaît dans le chat.
- Une autorisation pendant que des sous-agents travaillent : elle doit rester réglable depuis Mirador.
- Deux sessions qui écrivent le même STATUS.md : chaque « En cours » affiche sa session ; Réglages › Intégrations doit reconnaître ta règle actuelle.
- Langue : passer en English (en direct ; menus de macOS au relancement) et relire le ton ; restés en français exprès : consignes aux modèles, règle de CLAUDE.md, sections de STATUS.md.
## Prochaine étape
- Essai réel d'une session sans éditeur (écrans bloquants) ; Tauri sous Windows et Linux.
## Bloquants
- Pas de machine Windows ni Linux pour l'essai réel.
