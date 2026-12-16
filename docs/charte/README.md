Mirador est une app macOS perso : une tour de contrôle pour les sessions Claude Code qui tournent dans les fenêtres Cursor. Elle vit d'abord dans l'encoche du Mac, et s'ouvre en grand quand il faut voir tous les workspaces d'un coup. On y passe quelques secondes, souvent : la charte sert à lire vite, à répondre vite, puis à retourner au travail.

Elle prend pour symbole un objectif, vu de face : une bague fine et une lentille orange, ce que regarde le guetteur. Dans l'app, tout est gris, comme une app d'Apple, avec un seul orange moyen pour ce qui t'attend ; le logo y reste monochrome, sauf quand il marque ce qui attend : il prend alors cet orange.

## Principes

- **L'encoche est la porte d'entrée.** On répond depuis l'encoche ; la fenêtre n'est que le grand format. L'encoche prend par défaut la matière noire de l'écran (`notch-bg`), quel que soit le thème de l'app ; l'utilisateur peut la vouloir claire, ou comme l'app (« Thème de l'encoche »). On ne la colore jamais, on n'y ajoute que du texte, une pastille et des boutons.
- **L'orange, c'est ton tour.** `signal`, un orange moyen (#e8772e), marque ce qui t'attend : une pastille pleine qui pulse, le bouton Autoriser, le contour fin de la carte, le compteur. Rien d'autre n'est orange. Ce qui tourne prend l'accent du Mac (`run`), comme la sélection et les liens : c'est le système au travail ; ce qui se repose reste gris. L'utilisateur peut changer cette couleur dans Réglages › Apparence (nuancier de neuf teintes moyennes).
- **Natif, pas déguisé.** Mirador ressemble à une app d'Apple sur macOS 26 : barre latérale en verre posée en panneau, boutons en capsule, listes groupées, gris et accent du système, police SF Pro, SF Symbols. Les tokens habillent seulement ce que le système ne donne pas : les demandes, les états, l'encoche.
- **L'apparence du Mac décide.** Clair ou sombre suit le réglage du système, en direct ; l'accent (`run`) suit la couleur d'accentuation choisie. Un réglage Auto / Clair / Sombre existe, sur Auto par défaut.
- **Deux secondes pour comprendre.** Une demande se lit toujours dans le même ordre : projet · session, ce que Claude attend, puis les actions. Rien d'autre sur la carte.
- **Calme par défaut.** Gris système, cartes blanches, bleu immobile pour ce qui tourne. Seule la pastille d'une demande en attente pulse, dans l'encoche ; dans la fenêtre, seule la ligne « Claude travaille » du chat bouge.

## Ton et rédaction

- Français, ton professionnel, sans pronom : ni « tu » ni « vous », pas d'impératif dans les consignes. « Claude veut lancer une migration sur la base de dev. », « Claude pose une question. », « À choisir ci-dessous. » (choix d'Elouan, décembre 2026 ; tableau avant/après dans `docs/decisions.md`).
- Les boutons disent ce qu'ils font, verbe d'abord : « Autoriser », « Toujours autoriser », « Refuser », « Ouvrir dans Cursor », « Lancer avec Claude ».
- Les états tiennent en deux mots, toujours les mêmes : « En attente », « En cours », « À relire », « Au repos ». L'encoche compte : « 2 demandes », « Aucune demande ».
- Projet et session séparés par un point médian : « Jalon — Portail · Scope studio ». Le tiret cadratin sépare un produit de son module.
- Casse de phrase partout ; capitales seulement en `overline`. Pas d'emoji, pas de point d'exclamation.
- Une commande se montre telle quelle, en `code`, jamais reformulée : c'est elle qu'on autorise.

## Couleur

### Surfaces

| Token | Où |
| --- | --- |
| `paper` | Fond de la zone de contenu, entre les cartes. Gris système (#f2f2f4) en clair, #1c1c1e en sombre. |
| `sidebar` | Barre latérale en verre, panneau flottant à 8px du bord, `radius-xl` ; dans l'app, le matériau `.sidebar` du système. |
| `control-fill` / `control-fill-hover` | Fond des boutons secondaires, des capsules de la barre d'outils, de la barre de commande au repos. |
| `desktop` | Fond d'écran derrière la fenêtre, dans les aperçus seulement. |
| `card` | Cartes de workspace et de demande, panneau de détail. |
| `overlay` | Popover de la barre de commande, menus. |
| `sunken` | Bloc de commande dans une carte, champ désactivé, piste des crans. |
| `hover` | Survol d'une ligne, d'une carte, d'une entrée de barre latérale. |
| `line` | Liseré des cartes, séparateurs (décoratif). |
| `field-border` | Bordure des champs et boutons secondaires (3:1) : c'est elle qui dit qu'on peut cliquer ou saisir. |

En sombre, l'élévation se lit à la clarté : `paper` < `card` < `overlay`. Les liserés (`line`) sont des demi-pixels translucides, comme ceux du système.

### Texte

`ink` pour le contenu, `ink-2` pour le client, les dépôts et les libellés, `ink-3` pour l'heure et les exemples. Les trois tiennent 4,5:1 sur `paper` et `card` dans les deux thèmes ; sur `sunken` en clair, s'en tenir à `ink` et `ink-2`.

### Signal et accent

- `signal` (aplat, orange moyen) + `on-signal` (encre sombre : le blanc ne tient pas sur cet orange) : le symbole « En attente » des listes et la pastille de l'encoche, le compteur de la barre latérale, le bouton Autoriser et le contour d'un pixel de la carte qui attend. Un seul bouton plein par carte. `signal-text` (plus sombre en clair) pour l'orange en texte.
- `run` (+ `on-run`) est l'accent du système (bleu par défaut) : sélection, interrupteur, lien, bouton principal d'un écran sans demande. L'orange dit « à toi », l'accent dit « c'est le système ».
- « Couleur » (Réglages › Général) colore `signal` et `run` ensemble : l'orange de la charte par défaut, une des neuf teintes du nuancier, ou « Couleur d'accent du Mac » (« Couleur d'accent du système » sous Windows et Linux), une pastille multicolore en tête du nuancier, comme « Multicolore » dans les Réglages Système. L'app lit l'accent (Mac : `controlAccentColor` en sRGB ; Windows : le registre ; Linux : le portail `org.freedesktop.appearance`) et le suit, en direct sur Mac et Linux, au retour au premier plan sous Windows ; le cœur en dérive les mêmes variantes que pour une teinte du nuancier, plus foncées sur la carte claire ou plus claires sur la sombre quand l'accent ne s'en détache pas (3:1). Un accent presque gris (Graphite, chroma OKLCH sous 0,05) ne colore que `run` : `signal` garde l'orange de la charte, pour que ce qui attend ressorte toujours du gris d'« Au repos ». Sans accent lisible (Linux sans portail), l'orange de la charte.
- `signal-text` : le mot « En attente », les compteurs de la barre latérale.
- **Couleurs de Linear** (écart voulu par Elouan, décembre 2026) : sur la page Linear, les labels, états, équipes et projets gardent la couleur choisie dans Linear, même orange. Les personnes restent grises : initiales en `ink` sur une pastille neutre. Labels en capsule teintée avec une pastille, colonnes sur un voile de la couleur de leur état (7 à 9 %), texte toujours en `ink`. Une couleur trop pâle est foncée en clair.
- `signal-soft` : fond du badge « En attente », halo de 4px autour d'une carte qui attend.
- `brand-vermillon` (#f05a28) est la couleur de la lentille, dans l'icône d'app et les fichiers de marque. Dans l'app, le symbole est monochrome (`Mark` en `tone: mono`) : l'orange de l'interface est `signal`, pas la marque. Écart assumé (décembre 2026) : en signe de l'état « En attente », le symbole entier prend `signal`, d'une seule encre, reflet évidé (`MarkGlyph`), jamais `brand-vermillon`.

### États

| État | Mot | Forme | Couleur |
| --- | --- | --- | --- |
| Attend une réponse | En attente | le symbole, « L'objectif », d'une seule encre ; dans l'encoche, pastille pleine qui pulse | `signal` (orange moyen) / `signal-soft` |
| En cours | En cours | anneau ouvert, immobile (dans le chat, « Claude travaille » : le symbole à bague ouverte, qui tourne) | `run` / `run-soft` |
| Terminé, PR à relire | À relire | coche | `done` / `done-soft` |
| Rien d'ouvert | Au repos | anneau plein estompé | `ink-3` / `control-fill` |
| Session plantée | Erreur | triangle | `danger` / `danger-soft` |

Un état porte toujours son mot et sa forme : la couleur ne suffit jamais seule. Le carmin (`danger`) n'apparaît qu'avec le triangle ou sur le bouton Refuser.

### Encoche

`notch-*` suivent le thème de l'encoche, pas celui de l'app : sombre par défaut, clair ou « Comme l'app » au choix (Réglages › Encoche ; Réglages › Fenêtre flottante sous Windows et Linux). Dans le code, l'encoche pose son propre thème (`colorScheme`, `data-theme`) et ses couleurs en découlent. `notch-bg` pour le fond, noir pur en sombre pour coller à l'écran ; `notch-surface` pour une carte de demande ; `notch-ink` et `notch-ink-2` pour le texte ; `notch-sunken` pour la commande ; `notch-fill` et `notch-fill-hover` pour les boutons secondaires, `notch-hover` pour les options ; `notch-danger` pour Refuser ; `notch-signal` + `on-notch-signal` pour la pastille et le bouton Autoriser, `notch-signal-text` pour le nombre écrit sur le fond.

## Typographie

Police système : SF Pro en interface, SF Pro Rounded pour le nom et l'encoche, SF Mono pour le code. Rien à embarquer : l'app suit les réglages d'accessibilité du Mac. Sous Windows et Linux, l'interface prend la police du système (Inter en secours) ; le nom, lui, reste en SF Pro Rounded grâce à sa version vectorisée.

| Style | Taille | Usage |
| --- | --- | --- |
| `page-title` | 26 / 32, 700 | Titre de vue (« Vue d'ensemble », « Linear ») |
| `headline` | 15 / 20, 600 | Nom d'un workspace, titre de carte |
| `body` | 13 / 18, 400 | Texte courant, demande de Claude |
| `body-strong` | 13 / 18, 600 | Boutons, nom de session, entrée active |
| `callout` | 12 / 16, 400 | Client, dépôts, dernière ligne d'une carte |
| `caption` | 11 / 14, 500 | Badges, compteurs, raccourcis |
| `overline` | 11 / 14, 600, +0,04em | En-têtes de section, en capitales |
| `wordmark` | 28 / 32, 600, Rounded | Le nom « mirador » |
| `notch-label` | 13 / 16, 600, Rounded | Encoche repliée |
| `code` | 12 / 16, SF Mono | Commande, identifiant d'issue |

Chiffres tabulaires (`monospacedDigit()`) dans les compteurs.

## Espacement, rayons, élévation

- Base de 4px : `space-2` entre boutons, `space-3` dans une carte compacte et entre cartes, `space-4` dans une carte de demande, `space-6` autour du contenu.
- Rayons : `radius-full` pour les boutons, la barre de commande, les segments et les pastilles ; `radius-md` (8px) pour les entrées de barre latérale et le bloc de commande ; `radius-lg` (14px) pour les cartes et listes groupées ; `radius-xl` (18px) pour le panneau latéral, le popover et les cartes de l'encoche ; `radius-window` (16px) pour la fenêtre ; `radius-notch` (24px) pour l'encoche déployée.
- Une carte sur `paper` : `card` + liseré `line` d'un demi-pixel + `shadow-card`. Une liste groupée : `card`, lignes de 44px séparées par `line`. Ce qui flotte : `overlay` + `shadow-overlay`. L'encoche déployée : `shadow-notch`.
- Contrôles de 28px (`control-md`), 22px dans l'encoche et les cartes compactes (`control-sm`).

## L'encoche

- **Trois états.** Repos : symbole monochrome à gauche, anneau gris à droite, rien ne bouge. Signal : « 2 demandes » et la pastille orange `notch-signal` qui pulse, un son discret à l'arrivée. Déployée : au clic ou au survol prolongé, l'encoche descend et montre jusqu'à trois demandes, puis « + 2 dans Mirador ».
- **Silhouette.** Repliée, elle épouse l'encoche matérielle et s'élargit de deux ailes de 64px au plus ; elle reste alors noire, même en thème clair, pour se fondre avec elle. Sur un Mac sans encoche, la capsule suit le thème choisi. Déployée, 560px au plus (`notch-width-max`), coins bas `radius-notch`.
- **Une carte de demande** : projet · session en `notch-ink-2`, la demande en `notch-ink`, la commande en `code`, puis Autoriser (`notch-signal`), Toujours, Refuser, et « Ouvrir dans Cursor ».
- **Mac sans encoche** : la même chose dans la barre de menus, avec le symbole en image modèle (`mirador-menubar-template.svg`) et un menu à la place du panneau.

## Mise en page de l'app

- Fenêtre de macOS 26 : barre latérale en verre de 220px, posée en panneau, avec les feux et le bouton pour la masquer. Barre d'outils unifiée : symbole et titre de la vue, barre de commande en capsule (⌘K), compteurs groupés dans une capsule à droite.
- Barre latérale en liste source : Vue d'ensemble et Linear en tête (icônes en accent), puis les workspaces épinglés, puis les autres par nom (sans groupe par client), chacun avec la forme de son état ; Réglages en pied. Le compteur orange n'apparaît que quand quelque chose t'attend.
- Quatre vues : **Vue d'ensemble** (« En attente » puis les workspaces), **Workspace** (demandes, sessions, état du projet tiré de STATUS.md, dossier), **Linear** (tableau ou liste, contrôle segmenté), **Réglages** (listes groupées : général avec l'apparence, la couleur du signal et le style du bouton Autoriser ; encoche ; intégrations ; règles « Toujours autorisé »).
- Titres de vue en 26px gras, comme les apps d'Apple ; sections en 13px semi-gras `ink-2` au-dessus de leur liste.
- **« En cours »** (une section « En cours : <tâche> » d'un STATUS.md, une par tâche : plusieurs sessions peuvent travailler dans le même dépôt) : en tête de l'état du projet, un bloc par tâche dans l'ordre du fichier, séparés par un filet `line`. Chaque bloc : « En cours · » puis le nom de la session qui l'écrit (`bubble.left` et nom en `ink-2`, souligné au survol, un clic ouvre sa conversation dans le chat ; rien quand aucune session n'est connue), le titre, une jauge fine de 4px en `run` (jamais `signal` : c'est le travail de Claude, pas une attente), « 3/7 » en chiffres tabulaires, puis la checklist (coche `ink-3` pour le fait, anneau en pointillés `run` pour l'étape en cours, anneau gris pour la suite). En compact, la jauge et « 3/7 » de la tâche la plus récente sous l'état d'un workspace dans la Vue d'ensemble (titre au survol, « +2 » en `ink-3` pour les autres tâches du workspace), et dans l'en-tête du chat celle (ou celles, « +1 ») de la session seulement, la liste en bulle au clic. Plusieurs STATUS.md : un bloc par dossier, le plus récent ouvert, les autres repliés sur une ligne (jauge de la première tâche, « +1 »). La jauge ne bouge que quand une case est cochée.
- **« Suivi des tâches dans STATUS.md »** (Réglages › Intégrations, et une étape du premier lancement) : l'état de la règle de Mirador dans `~/.claude/CLAUDE.md` avec la forme des états (coche « Déjà en place » ou « Règle personnelle détectée », anneau gris « Pas encore ajoutée », triangle pour une ancienne version), le chemin en `code` sur `sunken`, « Retirer » en secondaire et « Ajouter à CLAUDE.md » ou « Mettre à jour » en encre, puis « Texte ajouté à CLAUDE.md » replié : le bloc exact, marqueurs compris, en mono 11px sur `sunken`. Rien n'est écrit sans clic ; dans les réglages, chaque bouton demande confirmation.

## Mouvement

- L'encoche s'ouvre et se referme avec un ressort court (`.spring(response: 0.35, dampingFraction: 0.8)`), depuis l'encoche matérielle : elle grandit, elle n'apparaît pas.
- La pastille « En attente » pulse (halo de 0 à 6px, 1,6 s), dans l'encoche seulement. L'anneau « En cours » reste immobile. Dans la fenêtre principale, aucune boucle SwiftUI : sur Mac, une animation sans fin en SwiftUI redessine toute la fenêtre à chaque image (mesuré : 70 % d'un cœur, Mission Control saccadé).
- Seule exception, « Claude travaille » sous le dernier message du chat : le symbole en `run`, bague ouverte face au reflet, fait un tour en 2 s, et un reflet traverse les mots en 1,2 s toutes les 2 s. Ces deux boucles tournent dans le serveur de rendu (Core Animation sur Mac ; `transform` seul en CSS), jamais dans SwiftUI. Le temps écoulé depuis le dernier message (« Claude travaille · 1 min 12 s ») change une fois par seconde, sur cette ligne seulement.
- Une demande traitée quitte sa section en fondu (.2s) ; la carte du workspace reprend sa place dans la grille.
- `Réduire les animations` : plus de pulsation, de rotation ni de ressort, l'encoche s'ouvre en fondu.

## Iconographie

SF Symbols, en `hierarchical`, taille du texte qui les accompagne. Correspondances fixes :

| Sens | Symbole |
| --- | --- |
| En attente | `hand.raised.fill` |
| En cours | `circle.dotted` |
| À relire | `checkmark.circle` |
| Erreur | `exclamationmark.triangle` |
| Ouvrir dans Cursor | `arrow.up.forward.app` |
| Lancer une tâche | `arrow.right.circle` |
| Linear | `checklist` |

Pas de logo tiers dans l'interface (ni Cursor, ni Linear) : leur nom en texte suffit.

## Logo

- Le symbole, « L'objectif » : une bague de 5 unités d'épaisseur sur une grille de 64, une lentille ronde `brand-vermillon` au centre (rayon 12), un reflet blanc en haut à gauche. Fichiers du groupe Logos : `mirador-objectif.svg` (sur fond clair), `mirador-objectif-reverse.svg` (sur fond sombre), `mirador-objectif-mono.svg` (une seule encre, reflet évidé : pour l'app et les usages sans couleur), `mirador-objectif-app-icon.svg` (icône d'app sur la grille macOS, fond blanc), `mirador-objectif-menubar-template.svg` (image modèle de barre de menus). Les fichiers `mirador-mark*` et `mirador-app-icon.svg` sont l'ancienne encoche, gardés pour mémoire.
- Le nom s'écrit « mirador », en minuscules, en SF Pro Rounded Semibold, approche -0,02 em. Choix assumé : la licence d'Apple ne couvre pas cet usage en logo.
- Assemblage : symbole à lentille orange à gauche, nom à 16 unités, hauteur d'x centrée sur la bague. Les SVG vectorisés (`mirador-wordmark*.svg`, `mirador-lockup*.svg`) se fabriquent sur un Mac avec `vectorise-nom.py`, qui lit SF Pro Rounded du système.
- Zone de protection : le rayon de la lentille tout autour. Taille minimale : 16px. En 16 et 18px (encoche, barre de menus), la version mono.
- **Mirador Dev** (la version de développement, installée à côté de la publiée) : la même icône, lentille bleue (#2f6fed) au lieu d'orange (`apps/macos/Resources/AppIconDev.icon`). Cette variante ne sert qu'à elle.
- Interdits : recolorer la lentille dans une autre teinte que l'orange ou l'encre (sauf Mirador Dev), déplacer le reflet, épaissir la bague, ajouter une ombre ou un contour.
- Écart assumé, en signe d'état dans l'app (décembre 2026) : « En attente » se marque du symbole d'une seule encre `signal` (`MarkGlyph`), dès 11px. Sous 16px, la bague garde 1,25px au moins ; le reflet disparaît quand il couvrirait moins de deux pixels (12px sur un écran 1x). « Claude travaille » montre le symbole en `run`, bague ouverte vers le reflet, et le fait tourner : le seul endroit où le reflet bouge.

## Dans le code

- SwiftUI. Chaque couleur est un Color Set de l'asset catalog, au nom du token (`Color("signal")`, `Color("notch-bg")`), avec ses variantes Any et Dark.
- Les composants de `components/bundle.js` (`window.Mirador`, React 18 sans JSX) montrent le rendu et le comportement attendus : Mark, Button, StatusBadge, RequestCard, WorkspaceCard, CommandBar, Notch, Toast, et l'écran complet MiradorApp. Ce sont des références : l'app les reprend en SwiftUI, avec les mêmes noms.
- Sur une toile Design ou une page : charger `project/tokens.css`, puis `project/components/bundle.css`, puis `project/components/bundle.js` (après React 18). Le thème sombre s'obtient avec `data-theme="dark"` sur un élément parent.
