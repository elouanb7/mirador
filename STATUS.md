# État du projet — 13 décembre : mises à jour depuis l'app sur `progress-2026-12-13`, version 0.2.0 à fusionner ; brouillon 0.1.0 en reconstruction (Linux bloqué sur un runner)
## En cours : mises à jour depuis l'app, puis version 0.2.0
- [x] Cœur : réglage « Mises à jour automatiques », version affichée
- [x] Mac : Sparkle (clé EdDSA), encart de la barre latérale, Réglages › Général en tête, menus
- [x] Windows et Linux : outil de mise à jour de Tauri (clé minisign), même réglage, encart et menu
- [x] Clés : créées, gardées dans les secrets GitHub et le trousseau d'Elouan
- [x] CI : paquets signés pour la mise à jour, `appcast.xml` et `latest.json` sur le brouillon
- [x] README (installation, confidentialité), décisions
- [ ] Version 0.2.0 : pull request, fusion, tag, brouillon (la 0.1.0 reste en brouillon)
## Fait récemment
- Mises à jour depuis l'app (13 décembre, Mac et Tauri) : recherche à l'ouverture puis chaque jour, téléchargement en arrière-plan, puis « Installer et relancer » dans la barre latérale (au-dessus de « Forfait Claude »), le menu de l'icône et Réglages › Général, dont « Mises à jour » est maintenant la première section ; menu Mirador › « Rechercher une mise à jour… ». Mac : Sparkle, qui installe aussi en quittant ; Windows et Linux : seulement sur clic. Chaque paquet est vérifié avec nos clés ; le job de version écrit `appcast.xml` et `latest.json` après avoir vérifié la signature du .dmg. Version 0.2.0 dans tous les fichiers. Paquets limités à 40 min (un runner Linux a tourné 47 min dans le vide).
- 13 décembre : pull request #1 fusionnée, tag `v0.1.0` posé ; CI verte sur Mac, Linux et Windows (tests réparés pour Windows), CI raccourcie (une fois par changement), paquets Mac non signé, Windows et Linux sur une seule page de version en brouillon ; langue changée sans relancer ; Réglages › Workspaces par pages.
- Avant : Linear à plusieurs workspaces, règles « Toujours autorisé » ajoutées depuis Réglages, encoche (fermeture seule, ombre, îlot des MacBook Pro 2026, logo), monnaie des montants, page « Activité », tags, README anglais avec captures.
## À valider par Elouan
- Mises à jour : rien ne s'essaie avant une version publiée. Publier la 0.2.0, l'installer à la main (la 0.1.0 n'a pas de mise à jour), puis, à la version suivante, voir l'encart, « Installer et relancer », et le trousseau qui redemande l'accès aux clés (app non signée). Une app construite depuis les sources se verra aussi proposer la version publiée : couper « Mises à jour automatiques » pour la garder.
- Copier les clés de mise à jour (trousseau, compte « mirador » : clé Sparkle et clé Tauri avec son mot de passe) dans un gestionnaire de mots de passe : perdues, plus aucune mise à jour ne passe.
- Montants en euros, menu « Monnaie » ; encoche (logo qui pulse, ombre sur fond blanc, fermeture 1 s après la dernière réponse) ; Réglages › Règles › « Ajouter » ; Linear avec deux workspaces ; « Activité » (chiffres plausibles, temps actif).
- Réglages (Workspaces par pages, tags, clés, Stockage) ; Vue d'ensemble (jauge, filtres) ; « Continuer dans Mirador » (sessions sans éditeur, essai) ; langue : Français, English, Système sans quitter la page, ton de l'anglais.
## Prochaine étape
- Fusionner la pull request de la 0.2.0, poser le tag `v0.2.0` (le brouillon se prépare seul), relire puis publier ce brouillon (clic d'Elouan) ; laisser la 0.1.0 en brouillon. Plus tard : compte Apple Developer (`MIRADOR_SIGN_IDENTITY`), paquet Mac pour Intel, `CLAUDE.md` à corriger (le cahier des charges est dans un doc Claude).
## Bloquants
- Pas de machine Windows ni Linux pour l'essai réel ; le parcours de mise à jour ne s'essaie qu'avec deux versions publiées.
