# Étude : dictée et chat détachable

*7 décembre 2026. Deux demandes d'Elouan pour plus tard : sortir la conversation dans sa propre fenêtre, et dicter dans le champ du chat. Étude seulement, rien n'est codé. La partie dictée a été réécrite le même jour, après le refus de la dictée d'Apple : « elle va pas comprendre le multi langue et les mots précis ».*

## Résumé

- **Claude n'entend pas.** L'API Claude prend du texte et des images, pas de son : revérifié le 7 décembre 2026, Haiku 5.5 compris. La dictée de Claude Code, qui marche bien, est un service de transcription d'Anthropic réglé pour le code, à qui Claude Code donne le nom du projet et la branche comme indices. Elle n'a pas d'API publique.
- **Il faut donc un moteur de transcription à part, nourri du vocabulaire du workspace.** Le mélange des langues dépend du moteur. Les mots précis (fichiers, fonctions, commandes) dépendent surtout des indices qu'on lui donne.
- **Sur le français mêlé d'anglais, les services en ligne sont devant.** ElevenLabs Scribe et AssemblyAI sont en tête du seul banc indépendant trouvé. Whisper, le moteur local le plus répandu, y est dernier, et Parakeet, local aussi, au milieu. Les meilleurs services prennent une liste de mots, pour 0,20 à 0,30 $ de l'heure de parole.
- **Recommandation** : par défaut, ElevenLabs Scribe v3 avec une clé, appelé par le cœur Rust (le même sur Mac, Windows et Linux), avec le vocabulaire du workspace. En option, une relecture du texte par Claude Haiku : ce serait une nouvelle exception à « Mirador ne fait jamais travailler Claude », à accepter ou non. Sans clé, Whisper en local. Un essai sur la voix d'Elouan confirme le choix avant de coder.
- **Chat détachable** : presque tout se fait côté Swift ; le cœur ne gagne que deux réglages. Une deuxième fenêtre AppKit reprend l'état du chat ⌘K ; « toujours au premier plan » passe par le niveau flottant de cette fenêtre.

## Dictée

### Le besoin

- Elouan parle français avec des mots anglais : identifiants (`parse_settings`), fichiers (`ChatPanel.swift`), bibliothèques (SwiftUI, Tauri), commandes (`cargo test`).
- À l'essai, le moteur d'Apple a écrit « la fonction par setting dans le cœur russe » pour `parse_settings` et Rust, et les mots à favoriser n'y changeaient rien.
- Deux problèmes distincts :
  - **le mélange des langues** : un moteur qui fixe une langue par phrase écorche l'autre ;
  - **les mots du projet**, que personne d'autre n'emploie : seul un indice les fait sortir bien écrits.

### Ce qui a été vérifié

- **API Claude** : « All current models support text and image input, text output » (vue d'ensemble des modèles) ; aucun bloc audio dans l'API Messages.
- **Dictée de Claude Code** : « Transcription is tuned for coding vocabulary […] your current project name and git branch name are added as recognition hints automatically. » Compte claude.ai obligatoire, aucune API : Mirador ne peut pas s'y brancher sans le jeton OAuth.
- **Banc indépendant sur le mélange des langues** (ServiceNow, juin 2026, 7 moteurs, dont français-anglais et français canadien-anglais) :
  - ElevenLabs Scribe v2 et AssemblyAI Universal-3 Pro en tête, Gemini 3 Flash juste derrière ;
  - Whisper large-v3-turbo dernier (16 à 61 % de mots faux) ; sans langue imposée, il traduit en anglais au lieu de transcrire ;
  - Deepgram Nova-3 garde le sens mais perd des détails ; Voxtral Small et Parakeet v3 entre les deux ;
  - chez tous, les erreurs tombent surtout sur les passages en anglais.
- **Chiffres des fournisseurs eux-mêmes**, plus récents, à prendre avec prudence :
  - AssemblyAI-STT-3.7 (novembre 2026) : 6,2 % d'erreurs sur 16 jeux mêlés (anglais-français : 7,1 %), devant Scribe v3 (6,8 %), Soniox (10,2 %), OpenAI et Deepgram (17 % et plus) ;
  - Mistral Voxtral Transcribe 3 (1er décembre 2026), une langue à la fois (FLEURS) : 4,5 % pour Mini, devant Scribe v2 (4,9 %), GPT Transcribe (5,6 %) et Whisper large-v3 (14,9 %).
- **OpenAI `gpt-transcribe`** (juillet 2026) vise ce cas : `languages` accepte plusieurs langues, `prompt` un contexte libre, `keywords` des mots. Aucun banc indépendant ne le classe encore.
- **Ce que font les autres** : Wispr Flow lit les noms de variables et de fichiers ouverts dans Cursor pour les écrire juste ; Handy (Tauri et Rust, open source) fait tourner Whisper et Parakeet en local sur les trois systèmes.

### Options comparées

| Moteur | Français + anglais technique | Vocabulaire | Local ou en ligne | Coût par heure de parole | Latence | Clé | Windows, Linux |
|---|---|---|---|---|---|---|---|
| Apple `SpeechAnalyzer` | Français propre, termes anglais écorchés (essai) | Sans effet | Mac, sur l'appareil | Gratuit | 5,5 s en 0,17 s | Non | Non |
| Whisper large-v3-turbo (`whisper-rs`) | Le plus faible sur le mélange | `initial_prompt`, 224 jetons, « pas très fiable » selon OpenAI | Local ; 1,5 Go (547 Mo compressé) ; Metal, CUDA, Vulkan | Gratuit | ≈ 1 s pour 15 s sur un Mac récent (source secondaire) | Non | Oui |
| NVIDIA Parakeet TDT 0.6B v3 | Bon en français (5,2 % sur FLEURS), langue détectée seule ; mélange non mesuré | Aucun, hors NeMo (Python, GPU) | Local ; 0,6 milliard de paramètres | Gratuit | 110 fois le temps réel (M4 Pro) | Non | Oui |
| Mistral Voxtral Realtime 4B, poids ouverts | Français : 6,4 % en direct ; 13 langues | Non documenté en local | Local mais lourd : 8,9 Go (≈ 2,3 Go en 4 bits), outils communautaires | Gratuit | Direct, 2,5 fois le temps réel (M3 Max) | Non | Difficile (carte de 16 Go conseillée) |
| **ElevenLabs Scribe v3** (v3 Live en direct) | En tête du banc indépendant (en v2) | `keyterms` : 1 000 par fichier, 100 en direct, modifiables en cours | En ligne | 0,20 $, + 0,05 $ pour les mots ; direct 0,22 $ | Direct ≈ 150 ms | Oui | Oui |
| AssemblyAI-STT-3.7 | Mélange natif ; en tête de son propre banc | `keyterms_prompt` (1 000) et `prompt` | En ligne (serveurs européens possibles) | 0,21 $, + 0,05 $ par option ; direct 0,30 $ | Fichier ou direct | Oui | Oui |
| OpenAI `gpt-transcribe` | Prévu pour le mélange (`languages`) ; pas encore classé | `prompt` libre et `keywords` | En ligne | 0,27 $ ; direct (`gpt-live-transcribe`) 1,02 $ | Fichier ou direct | Oui | Oui |
| Mistral Voxtral Mini Transcribe 3 | Meilleur chiffre maison sur une langue ; mélange non documenté | `context_bias` (mots ou texte libre) | En ligne, en Europe | ≈ 0,18 $ ; direct 0,48 $ | Direct, 480 ms par défaut | Oui | Oui |
| Deepgram Nova-3 multilingue | Milieu de tableau, perd des détails | `keyterm`, ≈ 100 mots | En ligne | 0,31 à 0,35 $, + 0,08 $ pour les mots | Direct < 300 ms | Oui | Oui |
| Google Chirp 3 | Aucun banc sur le mélange trouvé | `PhraseSet`, 1 000 expressions | En ligne | ≈ 0,96 $ | Direct | Oui (Google Cloud) | Oui |
| Relecture par Claude Haiku 5.5, après un moteur | Corrige d'après le contexte, sans réentendre | Tout le vocabulaire et la conversation | En ligne (Anthropic) | ≈ 0,0004 $ par dictée | + 0,5 à 1,5 s (estimation) | Clé Anthropic, déjà prévue | Oui |

- Une heure de parole, c'est beaucoup : 30 min de dictée par jour coûtent ≈ 4 $ par mois avec Scribe.
- À surveiller en local : Kyutai `stt-1b-en_fr` (français et anglais seulement, en direct, déjà en Rust) et Qwen3-ASR (poids ouverts, accepte un contexte). Ni l'un ni l'autre n'est mesuré sur du vocabulaire technique.

## Recommandation dictée

1. **Tout dans le cœur Rust** (`core/src/dictation/`) : capture du micro (`cpal`), choix du moteur, vocabulaire, envoi, réglages. Les apps Mac et Tauri n'ont que le bouton micro et le texte qui s'écrit ; Windows et Linux ont donc la dictée d'office.
2. **Par défaut : ElevenLabs Scribe v3, avec une clé.**
   - Pourquoi : en tête du seul banc indépendant sur le français mêlé d'anglais, la plus longue liste de mots, et le moins cher du groupe de tête.
   - La clé va dans « Réglages › Clés API », au trousseau, vérifiée avant d'être enregistrée, comme celles de Linear, Anthropic et TypeSafe.
   - Geste : l'audio s'enregistre pendant l'appui et part au relâché, avec 1 000 mots. Le direct (Scribe v3 Live, texte en gris pendant qu'on parle, 100 mots) peut venir ensuite.
   - Le moteur reste un réglage (un trait `Transcriber` dans le cœur) : AssemblyAI-STT-3.7 et OpenAI `gpt-transcribe` se branchent de la même façon. OpenAI est le plus discret sur les données (voir « Confidentialité »).
3. **Sans clé : Whisper large-v3-turbo en local** (`whisper-rs`), langue `fr`, vocabulaire dans `initial_prompt`. Moins bon sur l'anglais glissé dans le français, mais gratuit, privé, identique sur les trois systèmes. Le modèle se télécharge à la demande dans le dossier de données, jamais dans le dépôt. Parakeet v3 est à essayer à côté : plus rapide, mais sans liste de mots.
4. **Apple n'est plus retenu pour le bouton micro.** La dictée du système (fn fn) reste utilisable dans le champ, sans rien coder.
5. **Jamais d'envoi automatique** en fin de dictée : ↩ ou clic, comme pour tout message. Claude Code a une option `autoSubmit` ; Mirador ne la reprend pas.

### Vocabulaire donné au moteur

Le cœur connaît le workspace de la conversation ⌘K. Il prépare la liste à l'ouverture du chat, la garde en cache par workspace, et la coupe à la limite du moteur, dans cet ordre :

1. **La liste de l'utilisateur** (Réglages › Dictée) : noms propres, clients, jargon. Toujours gardée.
2. **Le workspace** : nom, client, mots-clés (déjà dans le registre), branche git.
3. **La conversation en cours** : mots entre backticks, chemins et noms de fonctions des derniers messages (le cœur lit déjà la transcription de Claude Code).
4. **Les fichiers du dépôt** : `git ls-files`, noms sans extension (`ChatPanel.swift` donne `ChatPanel`), les plus récemment modifiés d'abord (`git log --name-only`).
5. **Une petite liste commune** : cargo, SwiftUI, Tauri, async, commit…
6. Plus tard peut-être, les symboles du code (fonctions, types), par une passe légère : coûteux sur un gros dépôt.

- **Mise en forme selon le moteur** : une liste de termes pour Scribe, AssemblyAI, Voxtral et Deepgram ; une phrase d'exemple pour Whisper, qui imite le style de son invite ; un contexte libre et des mots-clés pour OpenAI.
- **Remise en forme sans IA, après la transcription** : quand « parse settings » correspond à `parse_settings` du vocabulaire, le cœur remet la forme exacte. Règle simple et testable, pour tous les moteurs.
- **Jamais** de chemin complet ni de contenu de fichier : des noms seulement.

### Option : relecture par Claude Haiku (à décider)

- **Ce que ça fait** : le texte transcrit, le vocabulaire et les deux ou trois derniers messages partent à Haiku 5.5. Il renvoie le même texte, mots techniques corrigés, sans reformuler (sortie JSON contrainte, effort `low`, comme pour le choix du projet).
- **Coût** : ≈ 3 000 jetons en entrée et 200 en sortie, soit ≈ 0,0004 $ par dictée ; 100 dictées par jour font ≈ 1 $ par mois.
- **Latence** : + 0,5 à 1,5 s après la transcription (estimation, à mesurer). Avec la clé Anthropic seulement : `claude -p` démarre Claude Code d'abord, trop lent pour une dictée.
- **Affichage** : le texte brut s'écrit d'abord, puis la version relue le remplace, mots changés soulignés ; ⌘Z revient au brut. Haiku peut « corriger » un mot juste : Elouan relit avant d'envoyer.
- **La règle** : ce serait une deuxième exception à « Mirador ne fait jamais travailler Claude ». Haiku n'y code pas, il corrige un texte de l'utilisateur, mais l'exception demande un accord explicite. Sans Claude, la même relecture peut passer par Ollama en local (déjà une étape du choix du projet), plus lente et moins sûre.
- **Utile ?** Claude Code lit déjà la demande avec le contexte du projet et comprend souvent « cœur russe ». La relecture sert surtout au texte qu'Elouan relit avant d'envoyer, et aux noms exacts. À juger sur l'essai.

### Confidentialité

- **En ligne, l'audio quitte la machine**, et le vocabulaire avec lui : noms de fichiers, de fonctions, de clients. Le texte des réglages dit ce qui part et où, comme pour le choix du projet.
- **Selon le fournisseur** (politiques standard, sans contrat Entreprise) :
  - OpenAI : la transcription de fichiers ne garde rien et n'entraîne rien ; le direct garde 30 jours (surveillance des abus) ;
  - ElevenLabs : garde l'audio et le texte « pour améliorer ses services » ; la conservation zéro est réservée aux comptes Entreprise ;
  - AssemblyAI : audio effacé sous 24 à 48 h, texte sous 30 jours ; peut servir à l'entraînement, sauf refus ou serveurs européens ;
  - Mistral : 30 jours (surveillance des abus), en Europe ; conservation zéro possible ;
  - Deepgram : `mip_opt_out=true` à chaque requête pour rester hors de l'entraînement, sans surcoût depuis mars 2026 ;
  - Anthropic, pour la relecture : rien n'est gardé par défaut avec Haiku, pas d'entraînement.
- **En local (Whisper, Parakeet), rien ne sort.**

### Autorisations macOS

- **Micro** : la clé `NSMicrophoneUsageDescription` dans `Info.plist`, sinon macOS arrête l'app à la première capture. L'autorisation est demandée au premier clic sur le micro, jamais au lancement. La capture par le cœur se fait dans le processus de l'app : c'est l'app qui est autorisée.
- **Signature** : depuis le 7 décembre 2026, `bundle.sh` signe avec le certificat Apple Development d'Elouan (gratuit, « Personal Team ») : macOS reconnaît l'app d'une fabrication à l'autre, l'autorisation du micro ne sera demandée qu'une fois.
- **Notarisation** : avec le « Hardened Runtime », il faudra le droit `com.apple.security.device.audio-input`. L'autorisation « Reconnaissance vocale » n'est plus utile sans le moteur d'Apple.

### Décisions pour Elouan

1. **En ligne avec une clé, par défaut** : d'accord ? Avec quel service : ElevenLabs (recommandé pour la qualité), OpenAI (le plus discret sur les données), ou le gagnant de l'essai ?
2. **Relecture par Claude Haiku** : nouvelle exception à la règle, oui ou non ? Si oui : clé Anthropic seulement, éteinte par défaut ?
3. **Noms de fichiers et de fonctions envoyés au service** : toujours, ou réglable par workspace (projets clients) ?
4. **Sans clé** : Whisper en local (1,5 Go à télécharger), ou seulement la dictée du système ?
5. **Geste** : touche maintenue (⌥ ?) ou un clic pour démarrer et un pour arrêter ; texte au relâché, ou en direct (plus tard, moins de mots) ?

## Chat détachable

### Approche

- **`WindowGroup(for:)` et `openWindow(value:)` sont écartés.** Mirador a un cycle de vie AppKit (`MiradorMain`, `AppDelegate`, `MainWindowController`), sans `App` SwiftUI. Il faudrait réécrire le point d'entrée, et ces API créent une fenêtre par valeur, chacune avec son propre état.
- **Retenu : un `ChatWindowController` AppKit**, sur le modèle de `MainWindowController` et `NotchController`. C'est un `NSPanel` titré et redimensionnable, qui héberge la même vue `ChatHost` par un `NSHostingController`.
  - « Toujours au premier plan » : `level = .floating` (sinon `.normal`), avec `hidesOnDeactivate = false`, et `.fullScreenAuxiliary` pour rester au-dessus de Cursor en plein écran (à vérifier).
  - Position et taille sont gardées par `setFrameAutosaveName("MiradorChatWindow")`.
- **Un seul état.** `ChatState` (dans `WindowState`) garde la conversation choisie, les brouillons et la demande lancée. Il gagne une présentation : `docked` (dans la fenêtre principale) ou `detached` (dans sa propre fenêtre).
- **Jamais deux `ChatHost` à la fois** : sinon, les transcriptions seraient lues deux fois toutes les 2 s.

### Comportement proposé

- **Détacher, réintégrer** : « Détacher », dans l'en-tête du chat ⌘K, ferme le panneau et ouvre la fenêtre sur la même conversation, brouillon et focus compris. « Réintégrer » fait l'inverse.
- **Fenêtre détachée**, étroite (environ 420 × 640) :
  - en haut, le titre de la conversation, l'épingle « Toujours au premier plan » et « Réintégrer » ;
  - la liste des conversations, repliée dans un menu ;
  - en bas, le champ de saisie avec le micro.
- **Raccourcis** : ⌘K et le raccourci global mettent la fenêtre détachée devant, focus dans le champ, sans ouvrir la fenêtre principale. Échap ne la ferme pas, car c'est une fenêtre et non un calque ; ⌘W la ferme.
- **Liens et messages** : « Réglages » et « Intégrations » ouvrent la fenêtre principale sur la bonne page, et le chat reste détaché. Les messages comme « Cursor s'ouvre… » s'affichent dans la fenêtre détachée.
- **Présence de l'app** : tant que la fenêtre détachée est ouverte, Mirador reste une app normale (Dock, ⌘-Tab, menu Édition pour ⌘C et ⌘V), même fenêtre principale fermée.
- **Envoi d'un suivi** : `FollowUpSender` met Cursor devant ; la fenêtre épinglée reste visible par-dessus.

### Ce qui change, fichier par fichier

- `Chat/ChatModel.swift` : présentation (`docked` ou `detached`) et épingle dans `ChatState` ; `open()` suit la présentation.
- `Chat/ChatLayer.swift` :
  - `ChatHost` passe dans un fichier à part, pour servir aux deux présentations, et reçoit le style ;
  - `ChatLayer` ne dessine rien quand le chat est détaché, et `EscapeToClose` ne sert qu'en mode docké ;
  - `openSettings` et `openIntegrations` montrent la fenêtre principale au lieu de fermer le chat.
- `Chat/ChatPanel.swift` : un style `docked` ou `detached`. En mode détaché : sans ombre de calque ni trait `isModal`, et la liste des conversations passe dans un menu sous une certaine largeur. L'en-tête porte « Détacher », l'épingle et « Réintégrer ».
- `Chat/ChatWindowController.swift` (nouveau) : le `NSPanel`, son niveau, son cadre gardé, une couche de messages. Son délégué gère la fermeture : le chat se ferme, la présentation reste.
- `Window/MainWindowController.swift` :
  - possède le `ChatWindowController`, avec le même `model` et le même `state` ;
  - `showChat()` choisit la bonne fenêtre ;
  - `windowWillClose` ne repasse pas en app accessoire si le chat détaché est ouvert ;
  - `installMainMenuIfNeeded` sert aux deux fenêtres, et `isVisible` compte les deux.
- `Window/MainWindowView.swift` : ⌘K et le champ de la barre d'outils mettent la fenêtre détachée devant au lieu d'ouvrir le calque.
- `AppDelegate.swift` : `applyPresence` tient compte de la fenêtre détachée.
- Cœur : deux réglages, `chat_detached` et `chat_on_top`, rangés avec les autres réglages, pour que l'app Windows/Linux les reprenne. Le cadre de la fenêtre reste au système.

### Windows et Linux (Tauri)

- Une deuxième `WebviewWindow` (étiquette `chat`), avec `always_on_top` à la création ou `set_always_on_top` ensuite. Position et taille passent par `tauri-plugin-window-state`. Ce plugin ne garde pas « toujours au premier plan » : le réglage du cœur s'en charge.
- Les deux fenêtres sont deux webviews : l'état du chat doit donc vivre en Rust et leur parvenir par événements.
  - C'est une raison de plus pour passer dans le cœur ce qui reste dans `ChatState`.
  - Le rattachement de la session lancée y est déjà prévu (docs/decisions.md).
- Sous Wayland, le compositeur peut ignorer « toujours au premier plan » (à vérifier).

## Plan en étapes

1. Essai à l'aveugle de la dictée, sans toucher à l'app : 20 phrases typiques d'Elouan, enregistrées une fois, passées dans Scribe v3, AssemblyAI-STT-3.7, `gpt-transcribe`, Voxtral Mini Transcribe 3 et Whisper turbo local, avec et sans vocabulaire, puis avec la relecture Haiku. Résultats dans docs/verifications.md. Quelques centimes de clés d'essai. (1 session courte)
2. Chat détachable sur Mac : `ChatWindowController`, présentation dans `ChatState`, style compact de `ChatPanel`, deux réglages du cœur. (1 session)
3. Dictée dans le cœur : `core/src/dictation/` (capture, moteur choisi, vocabulaire, remise en forme), clé dans « Clés API », bouton micro sur Mac, `NSMicrophoneUsageDescription`. (1 à 2 sessions)
4. Selon les décisions : relecture Haiku, Whisper local sans clé. (1 session)
5. Avec le portage du chat ⌘K sur Windows/Linux : fenêtre détachée Tauri et bouton micro ; le cœur fait déjà la dictée. (1 à 2 sessions)

## Questions ouvertes

- **Langues déclarées au moteur** : français et anglais par défaut ; faut-il un réglage pour d'autres langues ?
- **Fermer la fenêtre détachée** : est-ce que ça ferme le chat (le prochain ⌘K la rouvre détachée) ou est-ce que ça le réintègre ?
- **Spaces** : la fenêtre épinglée doit-elle suivre sur tous les Spaces ?
- **Focus après un suivi** : le rendre à la fenêtre détachée, ou le laisser à Cursor ?

## Sources

Dictée (consultées le 7 décembre 2026) :

- API Claude : modèles https://platform.claude.com/docs/en/about-claude/models/overview ; Haiku 5.5 https://platform.claude.com/docs/en/models/haiku-5-5/overview ; API Messages https://platform.claude.com/docs/en/api/messages ; conservation des données https://platform.claude.com/docs/en/manage-claude/api-and-data-retention
- Dictée de Claude Code : https://code.claude.com/docs/en/voice-dictation
- Banc ServiceNow sur le mélange des langues (9 juin 2026) : https://huggingface.co/blog/ServiceNow-AI/code-switching
- ElevenLabs : prix https://elevenlabs.io/pricing/api ; mots-clés https://elevenlabs.io/docs/eleven-api/guides/how-to/speech-to-text/batch/keyterm-prompting ; conservation https://elevenlabs.io/docs/eleven-api/resources/zero-retention-mode
- AssemblyAI-STT-3.7 (18 novembre 2026) : https://assemblyai.com/blog/universal-3-5-pro-code-switching-contextual-prompting ; prix https://www.assemblyai.com/pricing.md ; données https://www.assemblyai.com/docs/data-retention-and-model-training.md
- OpenAI : https://developers.openai.com/api/docs/guides/speech-to-text ; https://developers.openai.com/api/docs/models/gpt-transcribe ; lancement et prix https://dev.to/lukeocodes/gpt-transcribe-makes-context-the-new-asr-feature-1hi1 ; données https://developers.openai.com/api/docs/guides/your-data ; invite de Whisper https://developers.openai.com/cookbook/examples/whisper_prompting_guide
- Mistral : Transcribe 3 (1er décembre 2026) https://mistral.ai/news/voxtral-transcribe-3-tech-deep-dive/ ; Transcribe 2 https://mistral.ai/news/voxtral-transcribe-2 ; `context_bias` https://docs.mistral.ai/studio/audio/speech-to-text/bias-context-and-vocabulary ; Realtime 4B https://huggingface.co/mistralai/Voxtral-Mini-4B-Realtime-2602 ; `voxtral.c` https://github.com/antirez/voxtral.c ; conservation zéro https://docs.mistral.ai/admin/monitor-comply/zero-data-retention
- Deepgram : prix https://deepgram.com/pricing ; mots-clés multilingues https://deepgram.com/blog/deepgram-expands-nova-3-with-10-new-languages-and-multilingual-keyterm-prompting ; entraînement https://developers.deepgram.com/docs/the-deepgram-model-improvement-partnership-program
- Google Chirp 3 : https://docs.cloud.google.com/speech-to-text/docs/models/chirp-3 ; prix https://cloud.google.com/speech-to-text/pricing
- Parakeet v3 : https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3 ; vitesse en Core ML https://huggingface.co/FluidInference/parakeet-tdt-0.6b-v3-coreml ; mots favorisés dans NeMo https://docs.nvidia.com/nemo/speech/latest/asr/asr_customization/word_boosting.html
- Whisper : https://github.com/ggml-org/whisper.cpp ; `whisper-rs` https://docs.rs/whisper-rs/latest/whisper_rs/struct.FullParams.html ; vitesse sur Mac (source secondaire) https://www.promptquorum.com/local-llms/apple-silicon-whisper-metal-benchmark
- À surveiller : Kyutai https://huggingface.co/kyutai/stt-1b-en_fr ; Qwen3-ASR https://arxiv.org/abs/2601.21337
- Autres apps : Wispr Flow https://docs.wisprflow.ai/articles/4678293671-feature-context-awareness ; Handy https://github.com/cjpais/Handy
- Premier essai d'Apple : https://developer.apple.com/documentation/speech/speechanalyzer

Chat détachable :

- Tauri, `WebviewWindowBuilder` : https://docs.rs/tauri/latest/tauri/webview/struct.WebviewWindowBuilder.html ; état des fenêtres : https://v2.tauri.app/plugin/window-state/
