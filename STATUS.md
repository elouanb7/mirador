# État du projet — 8 décembre : retours fusionnés, partie Tauri portée (réglages, dictée, sessions sans éditeur)
## Fait récemment
- Mac et Tauri : logo de Mirador pour « En attente », animation « Claude travaille · 1 min 12 s », barre de défilement à part dans la liste du chat.
- Mac : Vue d'ensemble qui ne défile plus toute seule, « Autre projet » en liste courte avec filtre ; ombre de l'encoche (la fenêtre ne rétrécit plus tant que l'encoche est ouverte) ; dossier seul, cache du chat, jauges d'usage, « Vue d'ensemble », onglets des questions, file de l'encoche, dictée, essai « Sans éditeur ».
- Tauri : onglets Clés API et Dictée (ElevenLabs, Wispr Flow ; capture par cpal), « Sans éditeur », sessions lancées dans Mirador (suivi, Interrompre, Arrêter, Reprendre, écrans bloquants), micro dans le champ.
- Vérifié après fusion : typecheck, vite, prettier, clippy, 30 tests Tauri, 371 du cœur, 19 de la FFI, build de l'app Mac.
## À valider par Elouan
- Encoche : accepter une demande quand il en reste d'autres, puis la dernière ; l'ombre doit rester nette.
- Vue d'ensemble : plus de défilement tout seul vers « Sessions » ; chat › « Autre projet » : liste courte qui défile, avec filtre.
- Mac : dictée (⇧⌘D) et essai sans éditeur (Réglages › Éditeurs › « Sans éditeur »).
- Tauri : pas de clé Linear ; aucun moteur de dictée choisi d'office (l'audio partirait chez un tiers).
## Prochaine étape
- En pause (mise à jour de macOS) : 5 agents à relancer, travail gardé hors du dépôt (`mirador-agents-wip`, voir son RESUME.md) : noms et épingles des sessions, chat plus fluide, checklist « En cours » (un STATUS.md par dossier), « Couleur d'accent du Mac », icône en couches.
- Ensuite : quand Claude Code reprend une autorisation (mode auto), montrer la commande dans la carte « Notification » et ramener la fenêtre Cursor.
- Essai réel de l'app Tauri sous Windows et Linux (micro, trousseau, `claude`) : rien n'y a encore tourné.
- Tauri : « Ouvrir » depuis la fenêtre flottante doit ouvrir le chat sur une session lancée dans Mirador.
- Faire remonter dans l'encoche les écrans bloquants des sessions sans éditeur.
## Bloquants
- Pas de machine Windows ni Linux pour l'essai réel.
