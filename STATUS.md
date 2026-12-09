# État du projet — 9 décembre : chat fluide et « En cours » par session fusionnés
## En cours : plusieurs langues (anglais d'abord)
- [x] Cœur : réglage « Langue », module i18n (catalogue partagé, pluriels, dates), FFI et commande Tauri
- [ ] Cœur : textes produits par le cœur traduits (agent `i18n-core`)
- [x] Mac : `tr()`, changement de langue en direct, textes de l'app (3 agents fusionnés dans la copie)
- [x] Tauri : `t()`, textes de l'app (2 agents fusionnés dans la copie)
- [x] Test qui refuse un texte sans traduction anglaise (`core/tests/i18n_catalog.rs`)
- [ ] Vérifications complètes, aperçus en anglais
- [ ] Fusion dans main (copie `mirador-agents-wip/i18n`)
## Fait récemment
- Envoi depuis le chat : texte indicatif de Claude Code ignoré, lien seul et titre de la fenêtre au lieu de 2,4 s d'attente fixe, Mirador repasse devant, fenêtre réduite remise dans le Dock, fenêtre fermée rouverte (temps de chaque étape dans le journal).
- Chat : les messages tapés pendant que Claude travaille (file d'attente) s'affichent ; accessibilité : nom du volet de macOS 27 et bouton « Ouvrir Réglages Système ».
- Chat : plus de saut au dépliage d'un outil (0 pt), fondu au changement de conversation, « Images et liens » qui glisse depuis le bord (Mac et Tauri).
- « En cours » par session : chaque section de STATUS.md est attribuée à la session qui l'écrit (migration 12) ; règle STATUS.md à ajouter dans ~/.claude/CLAUDE.md depuis le premier lancement ou Réglages › Intégrations (Mac et Tauri).
- Carte « Autorisation à donner dans Cursor » (commande, Ouvrir dans Cursor, option « Ramener l'éditeur ») ; écrans bloquants des sessions sans éditeur dans l'encoche ; Tauri : « Ouvrir » vers le chat.
- Sessions : noms de Claude Code, épingles, « En cours » d'un STATUS.md, accent du Mac, icône en couches ; barre du haut macOS 27.
- Vérifié : 527 tests Rust, clippy, i18n, build Mac debug et release, Tauri `cargo check` ; Mirador relancé.
## À valider par Elouan
- Envoi depuis le chat : durée, focus rendu à Mirador, fenêtre réduite puis fermée ; un mot laissé dans la zone de Claude doit bloquer ; un message en file apparaît dans le chat.
- Une autorisation pendant que des sous-agents travaillent : elle doit rester réglable depuis Mirador.
- Deux sessions qui écrivent le même STATUS.md : chaque « En cours » affiche sa session ; Réglages › Intégrations doit reconnaître ta règle actuelle.
- Barre du haut quand la page défile dessous, et en plein écran ; renommer une session (clic droit).
- Chat : animations à l'œil (avec et sans « Réduire les animations ») ; la carte garde la largeur « avec liens » même liens fermés.
- Réglages › Encoche › « Ramener l'éditeur » ; Réglages › Général › couleur d'accent du Mac.
## Prochaine étape
- Essai réel d'une session sans éditeur (écrans bloquants) ; Tauri sous Windows et Linux.
## Bloquants
- Pas de machine Windows ni Linux pour l'essai réel.
