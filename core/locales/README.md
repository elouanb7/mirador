# Traductions de Mirador

Mirador est écrit en français. Chaque autre langue a son catalogue ici, `<code>.json` : un seul
objet JSON, le texte français en clé, sa traduction en valeur, les clés triées.

```json
{
  "Autorisation à donner dans {0}.": "Permission to give in {0}.",
  "Autoriser": "Allow",
  "{0} demande": "{0} request",
  "{0} demandes": "{0} requests"
}
```

Les trois parties de Mirador lisent les mêmes catalogues : le cœur (Rust) traduit ce qu'il écrit
lui-même (libellés, dates, phrases des demandes), l'app Mac les reçoit par la FFI, l'app Windows et
Linux les importe à sa construction. Le réglage est dans Réglages › Général › Langue (« Système »
par défaut : la langue du système, l'anglais si Mirador ne la parle pas).

## Dans le code

| | Texte simple | Avec valeurs | Selon un nombre | Texte gardé de côté |
|---|---|---|---|---|
| Rust | `tr!("Autoriser")` | `tr!("… dans {0}.", app)` | `trn!(n, "{0} demande", "{0} demandes")` | `tr_key!("…")` puis `i18n::translate(&x)` |
| Swift | `tr("Autoriser")` | `tr("… dans \(app).")` | `tr(n, one: "\(n) demande", other: "\(n) demandes")` | `trKey("…")` puis `tr(key: x)` |
| TypeScript | `t("Autoriser")` | `t("… dans {0}.", app)` | `tn(n, "{0} demande", "{0} demandes")` | `tk("…")` puis `t(x)` |

- La clé est le texte français tel qu'il s'affiche. Une valeur s'écrit `{0}`, `{1}`… (en Swift,
  chaque `\(…)` devient `{0}`, `{1}`… dans l'ordre) ; une traduction peut les déplacer.
- Les pluriels : le français met 0 et 1 au singulier, l'anglais 1 seul. Donner toujours les deux
  formes, jamais `n > 1 ? "s" : ""`.
- Le texte se calcule là où il s'affiche : un texte traduit gardé dans un `@State`, un `useState`
  ou une constante reste dans l'ancienne langue quand on la change.
- Pas de phrase coupée en morceaux traduits à part (`tr("Ouvrir") + " " + nom`) : une phrase entière
  avec ses valeurs, l'ordre des mots change d'une langue à l'autre.
- Un même mot français pour deux sens (« Annuler » : Cancel ou Undo) prend un contexte :
  `trc!("menu Édition", "Annuler")`, `tr("Annuler", context: "menu Édition")`,
  `tc("menu Édition", "Annuler")`. La clé du catalogue est alors le texte, le caractère `\u0004`,
  puis le contexte ; le français affiche le texte seul.

## Vérifier

`cargo test -p mirador-core --test i18n_catalog` lit tous les appels ci-dessus dans le code et
échoue s'il manque une traduction (il l'écrit, prête à coller), s'il en reste une que le code
n'utilise plus, si les `{0}` d'une clé et de sa traduction diffèrent, ou si les clés ne sont pas
triées. Les tests tournent en français (`.cargo/config.toml`) ; `MIRADOR_LANGUAGE=en` remplace la
langue du système pour une capture.

`cargo test -p mirador-core --test i18n_catalog -- --ignored --nocapture` liste les textes du code
Swift et TypeScript qui ressemblent à du français affiché tel quel : une aide pour trouver ce qui
reste à traduire.

## Ajouter une langue

1. `core/locales/<code>.json`, avec les mêmes clés que `en.json`.
2. `core/src/i18n.rs` : la variante de `Language` (code, nom dans la langue, règle du pluriel,
   catalogue dans `catalog_source`).
3. `apps/desktop/src/i18n.ts` : le catalogue dans `CATALOGS` et la règle du pluriel.
4. `apps/macos/Sources/Mirador/System/Localization.swift` : la règle du pluriel ;
   `apps/macos/Resources/<code>.lproj/InfoPlist.strings` et `CFBundleLocalizations` dans
   `Info.plist`.
5. `core/tests/i18n_catalog.rs` : le code dans `CATALOGS`.
6. Les mots que Claude écrit dans la langue, pour que Mirador les lise : les règles de CLAUDE.md
   (traduites dans le catalogue) lui font tenir STATUS.md et écrire les lignes de fin dans la
   langue de Mirador, donc les noms de sections dans `SECTION_NAMES` et `NOTHING`
   (`core/src/project_status.rs`), les lignes de fin dans `Label::words`
   (`core/src/reply_suggestion.rs`) et `CLOSING_MARKERS` (`core/src/summary.rs`), la section
   « En cours » d'une règle personnelle dans `Rule::is_personal` (`core/src/claude_rules.rs`).
   Les trois mots de la règle des lignes de fin traduite doivent être ceux de `Label::words` :
   `the_closing_lines_asked_for_are_the_ones_mirador_reads` le vérifie.

## Anglais : ton et glossaire

Phrases courtes et directes, comme le français de Mirador. Majuscule au premier mot seulement
(« Open in Cursor », « Always allow »), sauf les noms propres. Guillemets anglais “ ” à la place de
« », apostrophe ’, pas d'espace avant `:` `;` `?` `!` ni avant `%` (« 42 % » → « 42% »).

| Français | Anglais |
|---|---|
| Demande (autorisation ou question) | Request |
| Autorisation | Permission |
| Autoriser / Refuser | Allow / Deny |
| Toujours autoriser | Always allow |
| Répondre | Reply |
| Encoche | Notch |
| Fenêtre flottante (Windows, Linux) | Floating window |
| Vue d’ensemble | Overview |
| Aujourd’hui | Today |
| Réglages | Settings |
| Général | General |
| Session, workspace | Session, workspace |
| en cours / à relire / au repos (compteurs : « 3 en cours ») | running / to review / idle |
| En cours (titre : sessions au travail, liste d’un STATUS.md) | In progress |
| Non classé | Unsorted |
| Ponctuelle (session sans workspace) | One-off |
| Suggéré / Validé / Masqué | Suggested / Confirmed / Hidden |
| Épingler, épinglée | Pin, pinned |
| Reprendre (une session) | Resume |
| Choix du projet | Project picking |
| Brancher Claude Code | Connect Claude Code |
| Forfait Claude | Claude plan |
| Vignettes en direct | Live thumbnails |
| Réponse proposée | Suggested reply |
| Dictée / Relecture par Haiku | Dictation / Review by Haiku |
| Sessions sans éditeur (essai) | Sessions without an editor (trial) |
| Images et liens | Images and links |
| Barre de commande | Command bar |
| Raccourci global | Global shortcut |
| Couleur du signal | Signal color |
| Ouvrir dans Cursor | Open in Cursor |
| à l’instant / il y a 5 min | just now / 5 min ago |
| lundi 7 décembre | Monday, December 7 |

Restent tels quels : Mirador, Claude, Claude Code, Haiku, Jev, TypeSafe, Linear, Cursor, VS Code,
Ollama, les noms de touches (⌘, ⌥, ↩) et les titres de section qu’un STATUS.md écrit en français
(« Fait récemment », « À valider »…) quand le texte les cite pour les reconnaître.
