Le symbole de Mirador, « L'objectif » : une bague fine, une lentille orange `brand-vermillon` (#f05a28), un reflet blanc.

- `mirador-objectif.svg` : bague encre #1d1d1f, sur fond clair.
- `mirador-objectif-reverse.svg` : bague #f5f5f7, sur fond sombre.
- `mirador-objectif-mono.svg` : une seule encre #1d1d1f, reflet évidé. C'est la version de l'interface : l'app n'a pas d'orange.
- `mirador-objectif-app-icon.svg` : icône d'app, 1024px sur la grille macOS (corps de 824px, coins de 185px), fond blanc. Le seul endroit où l'orange se voit au quotidien : Dock, Launchpad, Cmd-Tab. C'est la référence des proportions ; l'icône que l'app installe est `AppIcon.icon` (plus bas).
- `mirador-objectif-menubar-template.svg` : image modèle de barre de menus, une seule encre noire, reflet évidé ; macOS la recolore selon le thème. Pour les Mac sans encoche.
- `mirador-mark*.svg`, `mirador-app-icon.svg`, `mirador-menubar-template.svg` : l'ancien symbole (l'encoche), gardé pour mémoire. Ne plus l'utiliser.

Le nom « mirador » se compose en SF Pro Rounded Semibold. Ses versions vectorisées, seul et avec le symbole à lentille orange, se fabriquent sur un Mac avec `vectorise-nom.py` et viendront s'ajouter ici.

## Icône de l'app Mac : `apps/macos/Resources/AppIcon.icon`

Une icône en couches au format Icon Composer (un dossier : `icon.json` et `Assets/*.svg`). macOS en tire lui-même les quatre styles des réglages Apparence : par défaut, sombre, transparent (Clear) et teinté (Tinted). `bundle.sh` la compile avec `actool` dans `Contents/Resources/Assets.car`, que `CFBundleIconName` désigne dans `Info.plist`.

Les couches, de haut en bas (l'ordre de `icon.json`) :

- Groupe « Lens » :
  - « Highlight » (`highlight.svg`) : le reflet, blanc. Masqué en teinté.
  - « Lens » (`lens.svg`) : la lentille, #f05a28. En teinté, `lens-mono.svg`, la lentille au reflet évidé, comme `mirador-objectif-mono.svg`.
- Groupe « Ring » : « Ring » (`ring.svg`), la bague, encre #1d1d1f ; #f5f5f7 en sombre.
- Fond : la couleur du document, blanc ; #1d1d1f en sombre.

Le transparent et le teinté prennent tous deux la variante « teintée » (Mono dans Icon Composer) : le système y recolore chaque couche d'une seule teinte, et le reflet évidé garde la lentille lisible.

Géométrie : chaque SVG fait 1024px et couvre tout le corps de l'icône ; le système applique la forme et la grille macOS. Les proportions sont celles de `mirador-objectif-app-icon.svg`, rapportées du corps de 824px à 1024px : bague de rayon 341,75 à 279,61, lentille de rayon 149,13 au centre, reflet de rayon 43,5 centré en (454,83 ; 454,83). Le verre et les reflets spéculaires sont les réglages par défaut d'Icon Composer, rendus par le système : les SVG restent plats. Pas d'ombre sous la bague ni sous la lentille (« kind » : « none ») : la charte interdit d'ajouter une ombre au symbole.

`apps/macos/Resources/AppIcon.icns` est l'icône de secours, plate (`CFBundleIconFile`). Sans `actool` (Command Line Tools seuls, ou Xcode antérieur à 26), `bundle.sh` le dit, garde ce `.icns` seul et retire `CFBundleIconName` : l'icône ne suit alors plus les styles.

Pour l'éditer :

1. Ouvrir `AppIcon.icon` dans Icon Composer (Xcode › Open Developer Tool › Icon Composer, ou `/Applications/Xcode.app/Contents/Applications/Icon Composer.app`), ou modifier directement les SVG et `icon.json`. Garder les noms de fichiers : `icon.json` les cite.
2. `apps/macos/Tools/make-icon.sh <dossier>` : refait `AppIcon.icns` depuis le style par défaut et dépose dans `<dossier>` un PNG de 1024px par style (`AppIcon-Default.png`, `-Dark`, `-ClearLight`, `-ClearDark`, `-TintedLight`, `-TintedDark`), rendus par `ictool`, l'outil en ligne de commande d'Icon Composer. Les regarder avant de valider.
3. `apps/macos/bundle.sh` : recompile `Assets.car`.
