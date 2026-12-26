<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/freefall-logo-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="assets/freefall-logo-light.png">
    <img src="assets/freefall-logo-light.png" alt="Freefall" width="320">
  </picture>
</h1>

<p align="center">
  <a href="https://github.com/walidboulanouar/freefall/actions/workflows/ci.yml"><img src="https://github.com/walidboulanouar/freefall/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="Licence : MIT"></a>
  <img src="https://img.shields.io/badge/macOS-14%2B-black?logo=apple" alt="macOS 14 ou ultérieur">
  <img src="https://img.shields.io/badge/Windows-preview-0078D4" alt="Aperçu Windows">
  <img src="https://img.shields.io/badge/Linux-preview-555555" alt="Aperçu Linux">
</p>

<p align="center"><a href="README.md">English</a> | <b>Français</b> | <a href="README.es.md">Español</a></p>

<p align="center"><b>L'alternative open source n° 1 à OpenAI Skydive. Parlez, il clique.</b></p>

<p align="center">
  <img src="assets/freefall-hook-talk-small.gif" alt="Freefall en action : vous dites ce que vous voulez, et le compagnon Freefall vole jusqu'au bon endroit à l'écran et s'en occupe." width="420">
</p>

Freefall est un agent vocal et visuel pour Mac, Windows et Linux (Windows et Linux en aperçu) qui fonctionne avec n'importe quel modèle : OpenAI, Anthropic, Google Gemini, OpenRouter ou un modèle exécuté sur votre propre machine. Il diffuse votre écran et votre voix en continu, commence à agir pendant que vous parlez encore et confie les jugements rapides à un modèle de décision véloce afin que le grand modèle se contente de planifier.

## Installation

> **Sécurité :** les seuls téléchargements officiels sont les fichiers de version sur [https://github.com/walidboulanouar/freefall/releases](https://github.com/walidboulanouar/freefall/releases) et l'installateur en une ligne sur [https://walidboulanouar.github.io/freefall](https://walidboulanouar.github.io/freefall/) (la commande `install.sh` ci-dessous) ou [freefall.run](https://freefall.run). Vérifiez chaque téléchargement par rapport au fichier `SHA256SUMS` de la version avant de l'installer. Des copies de ce README ailleurs peuvent pointer vers d'autres fichiers : signalez tout dépôt ou site similaire dans [une issue](https://github.com/walidboulanouar/freefall/issues).

La version 0.3.0 (17 déc. 2026) est disponible pour Mac, Windows et Linux. Mac : macOS 14 ou ultérieur sur Apple silicon ; les Mac Intel ne sont pas pris en charge ([voir ci-dessous](#intel-mac)). Windows et Linux sont en aperçu : un installateur MSI pour Windows (non signé pour le moment) et une AppImage Linux sont disponibles sur la [page des versions](https://github.com/walidboulanouar/freefall/releases/latest).

<p>
  <a href="https://github.com/walidboulanouar/freefall/releases/latest/download/Freefall-macOS.dmg"><img src="https://img.shields.io/badge/Download-Freefall%20for%20macOS-black?style=for-the-badge&logo=apple" alt="Télécharger Freefall pour macOS (DMG)"></a>
</p>

<p align="center">
  <sub>Remerciements particuliers à</sub><br>
  <a href="https://looot.ai/?utm_source=freefall&utm_medium=readme&utm_campaign=sponsor&utm_content=readme-top">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="assets/sponsors/looot-banner-dark.png">
      <source media="(prefers-color-scheme: light)" srcset="assets/sponsors/looot-banner-light.png">
      <img src="assets/sponsors/looot-banner-light.png" width="640" alt="looot : Donnez un portefeuille à votre agent. Plus de 4 500 API à utiliser. Commencez avec 2 $ offerts.">
    </picture>
  </a><br>
  <a href="https://github.com/loootai/looot">Ajouter une étoile à looot sur GitHub</a>
</p>

Une seule ligne dans le Terminal (vérifie le SHA-256 avant d'installer quoi que ce soit, sans sudo) :

```bash
curl -fsSL https://walidboulanouar.github.io/freefall/install.sh | sh
```

Homebrew n'est pas encore publié. Utilisez l'installateur en une ligne ou le DMG ci-dessus.

Depuis les sources (nécessite les Command Line Tools, `xcode-select --install`, sans Xcode, et Python 3.11+ ou [uv](https://docs.astral.sh/uv/)) :

```bash
git clone https://github.com/walidboulanouar/freefall && cd freefall
make app                      # Python brain in .venv + Freefall.app, one command
open app/build/Freefall.app
```

**Première ouverture du DMG.** Freefall n'est pas encore signé avec un identifiant développeur Apple (Apple Developer ID), donc macOS bloque la première ouverture :

1. Faites glisser Freefall dans Applications et ouvrez-le une fois. macOS indique qu'il ne peut pas le vérifier.
2. Ouvrez Réglages Système > Confidentialité et sécurité et cliquez sur **Ouvrir quand même** (sur macOS 14, vous pouvez plutôt faire un clic droit sur l'application et choisir **Ouvrir**).

Une seule fois suffit. L'installateur en une ligne ignore cette étape : il vérifie d'abord le téléchargement par rapport au `SHA256SUMS` de la version et ne supprime l'attribut de quarantaine de Freefall.app qu'ensuite.

L'application démarre son propre cerveau (`brain`). Avant même de choisir quoi que ce soit, **See it work first** sur la première page exécute « scroll down » en mode simulation (`dry run`) : sans modèle, sans clé, sans autorisation ; rien n'est capturé et rien ne quitte votre Mac. L'assistant de configuration demande ensuite trois autorisations, vous permet de choisir un modèle et de coller sa clé (enregistrée dans votre trousseau de session Keychain), vous indique clairement ce qui sera envoyé et à qui (voir [Ce qui quitte votre ordinateur](#ce-qui-quitte-votre-ordinateur)), puis lance une **simulation (`dry run`)** : Freefall planifie des étapes sur votre vrai écran et montre où il agirait, sans rien cliquer. Pas encore de clé ? Choisissez **Demo**, un modèle scripté qui ne nécessite ni clé ni réseau.

### Installer avec un agent IA

Vous pouvez demander à un agent de programmation IA d'installer Freefall. L'agent peut le télécharger et le compiler ; vous seul pouvez accorder les autorisations macOS, et elles doivent être accordées à **Freefall**, pas au terminal ni à l'éditeur de l'agent. Une autorisation accordée à Terminal, iTerm, Ghostty, Cursor ou VS Code ne sert à rien pour Freefall.app.

Étapes pour l'agent :

```bash
curl -fsSL https://walidboulanouar.github.io/freefall/install.sh | sh      # checks the SHA-256, installs Freefall.app, opens it
# or, from source:
git clone https://github.com/walidboulanouar/freefall && cd freefall && make app && open app/build/Freefall.app
```

Étapes pour vous, dans la fenêtre Freefall qui s'ouvre :

1. Choisissez un modèle et collez sa clé, ou choisissez **Demo** (sans clé) ou **Local** (Ollama sur ce Mac).
2. Lisez ce qui est envoyé et à qui, puis acceptez.
3. Activez **Freefall** dans Réglages Système > Confidentialité et sécurité > Enregistrement de l'écran et audio système, puis Accessibilité (sur macOS 27.3 et ultérieur, cette page s'appelle System & App Protection Override), puis Microphone. Après Enregistrement de l'écran, choisissez **Quitter et rouvrir**.
4. Maintenez le raccourci pour parler (⌃Space par défaut) et parlez, ou cliquez sur l'icône de la barre des menus et écrivez.

Ensuite, l'agent vérifie ce qui manque à Freefall.app elle-même :

```bash
cat ~/Library/Application\ Support/Freefall/readiness.json   # an empty problems list when ready
make doctor                                                  # source checkout only
```

L'application écrit `readiness.json` à son ouverture et à chaque requête (autorisations, si la clé du modèle est enregistrée, le raccourci pour parler ; jamais une clé ni votre texte). Dans `make doctor`, la section **Freefall.app's own permissions** est celle qui compte ; les autorisations en haut appartiennent au terminal et ne concernent que `freefall run` exécuté depuis celui-ci. Si une requête ne fait rien, la carte de réponse indique l'autorisation manquante et où l'activer.

**Aperçu Linux x86_64.** L'installateur en une ligne place l'AppImage dans `~/.local/bin/freefall`. L'exécuter sans argument vérifie la connexion et quitte. Pour une AppImage téléchargée, exécutez `chmod +x Freefall-linux-x86_64.AppImage` et remplacez `freefall` ci-dessous par `./Freefall-linux-x86_64.AppImage`.

Pour essayer la démo hors ligne avec un écran simulé, utilisez deux terminaux. Assurez-vous qu'aucun autre cerveau Freefall n'est en cours d'exécution.

1. Exécutez `freefall brain --provider fake:demo --decider local` dans le premier terminal. Attendez `brain listening` et vérifiez qu'il affiche `provider=fake:demo`.
2. Exécutez `freefall client --fake --mode dry-run --text hi` dans le second. Vérifiez la présence de `ok=true` et d'un message de mode simulation (`dry-run`). Le drapeau `--fake` simule le bureau. La première commande sélectionne le modèle hors ligne.
3. Appuyez sur Ctrl+C dans le premier terminal pour arrêter le cerveau.

**CLI Python.** Avec la CLI Python installée, exécutez `freefall run --provider fake:demo --decider local --text hi`. Si le clic habituel de la démo tombe en dehors de la capture d'écran, il utilise le centre à la place.

Terminal uniquement, sans application :

```bash
make demo                     # scripted dry run, no key needed
make doctor                   # what is missing, and how to fix it, in plain words
```

Pour tester l'accès aux fournisseurs, exécutez `freefall doctor --ping`. Cela envoie une courte requête texte à chaque fournisseur pris en charge disposant d'une clé et peut entraîner des frais. Cela utilise votre modèle configuré pour un fournisseur texte correspondant et les valeurs par défaut pour les autres. Pour tester un seul modèle, utilisez `freefall doctor --ping --ping-spec gemini:YOUR_MODEL_ID`. Un ping qui ne renvoie aucun texte dans les 20 tokens n'est pas concluant quant à l'accès au modèle et apparaît comme un contrôle échoué.

## Comment ça marche

<p align="center">
  <img src="assets/freefall-feature-how-it-works.png" alt="Comment fonctionne Freefall : le flux d'écran et la voix alimentent un modèle planificateur qui écrit une commande par ligne, un modèle de décision rapide répond aux questions simples, chaque ligne passe par une barrière de sécurité puis va à l'exécuteur sur votre Mac, et de nouvelles images reviennent en continu. Deux appuis sur Esc arrêtent tout ; toucher la souris ou le clavier met en pause.">
</p>

```mermaid
flowchart LR
    S[Flux d'écran<br/>filtré par changement, horodaté] --> P
    V[Voix<br/>transcriptions partielles] --> D
    D{Modèle de décision<br/>pour moi ? terminé ? risqué ?} --> P
    P[Modèle planificateur<br/>une commande par ligne] -->|chaque ligne dès qu'elle est écrite| G
    D --> G
    G[Barrière de sécurité<br/>règles, risque, confirmation] --> E[Exécuteur<br/>souris et clavier]
    E --> M[Votre Mac]
    M -->|nouvelles images| S
    U[Vous : Esc deux fois,<br/>souris ou clavier] -.->|arrêt ou pause| E
```

## Fonctionnalités

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/freefall-readme-hero-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="assets/freefall-readme-hero-light.png">
    <img src="assets/freefall-readme-hero-light.png" alt="Parlez, il clique. Une requête vocale, « Find Jev in Directory », et le curseur Freefall qui se déplace vers le champ de recherche d'une application de contacts sur Mac.">
  </picture>
</p>

- **Application macOS native.** Une application de barre des menus avec appui pour parler (maintenez le raccourci pour parler, ⌃Space par défaut), un compagnon à l'écran qui montre où il s'apprête à agir, et quatre modes d'entrée : Dry-run, Background (travaille dans une autre application pendant que votre pointeur reste immobile), Drive, et Guide (explique, pointe et dessine, n'agit jamais). Voir [L'application macOS](#lapplication-macos).
- **Réponses vocales, désactivées par défaut.** Les réponses sont écrites à l'écran. Activez Speak replies (Settings > Voice) et chaque réponse est lue à voix haute dès son arrivée, sur votre Mac sans clé et sans réseau. Une voix OpenAI est disponible en option. Le raccourci pour parler (⌃Space par défaut) ou Esc l'arrête immédiatement.
- **N'importe quel modèle.** Une seule chaîne `vendor:model` choisit le planificateur : OpenAI, Anthropic, Gemini, OpenRouter, Ollama, LM Studio, vLLM ou tout serveur compatible OpenAI. Ou votre abonnement ChatGPT, sans clé API, via la CLI Codex avec laquelle vous êtes déjà connecté. Aucun SDK fournisseur ; chaque adaptateur est un client HTTP léger.
- **Le meilleur modèle par défaut.** Au premier lancement, Freefall sélectionne le meilleur modèle fonctionnel issu du benchmark public ([BENCHMARKS.md](BENCHMARKS.md)), qui a réussi tous les contrôles de sécurité, et conserve ce choix. Un modèle que vous choisissez a toujours la priorité.
- **Connexion avec ChatGPT (Mac).** Un clic lance la connexion Codex et bascule sur votre abonnement ChatGPT, avec la divulgation habituelle au préalable.
- **Voix Live en duplex intégral (optionnelle).** `gemini-live-duplex-1` de Google écoute pendant qu'il parle : parlez par-dessus et sa voix ainsi que les actions en cours s'arrêtent ; dites « stop » et le travail s'arrête. Voir [Mode Live (aperçu)](#mode-live-aperçu).
- **Consentement avant la première image sur Windows et Linux.** Le client nomme chaque service hébergé qui reçoit votre écran et n'envoie rien tant que vous n'avez pas accepté.
- **Écran en continu.** Capture ScreenCaptureKit qui n'envoie que les images modifiées, redimensionnées et horodatées. Compatible Retina et multi-écrans. Masquez n'importe quelle application de la capture avec `--exclude-app <bundle id>`.
- **Entrée vocale.** Microphone en direct ou fichier WAV. Les transcriptions partielles sont analysées pendant que vous parlez, et l'agent démarre dès que la requête est complète.
- **Voix qui reste sur votre Mac.** `--stt whisper-local` (Settings > Voice > « Voice stays on this Mac ») convertit la parole en texte sur un serveur Whisper local sur `127.0.0.1` ; les autres hôtes, redirections et proxys sont refusés. Voir [Voix qui reste sur votre Mac](#voix-qui-reste-sur-votre-mac).
- **Parlez votre langue.** `--stt-language es` (ou `fr`, `de`, `pt-BR`, `ar`, `hi`, `zh`, `ja`, `ko`, `ru`...) est transmis à la reconnaissance vocale et indique au planificateur comment vous lire ; les commandes restent en anglais.
- **Commandes instantanées, sans modèle.** « Scroll down », « next tab », « zoom in », « press cmd+t », « click », « type hello », « open Safari », ainsi que « again » ou « a little more » après un défilement s'exécutent en environ une milliseconde sans appel de modèle ni clé, en passant par la même barrière de sécurité et le même mode que tout le reste. Tout le reste est envoyé au modèle. Voir [Grammaire des commandes](#grammaire-des-commandes).
- **Exécution des commandes au fil de l'eau.** Le planificateur écrit une commande par ligne (`click`, `type`, `press`, `drag`, `scroll`, ...) et chaque ligne s'exécute dès qu'elle est complète.
- **Modèle de décision rapide.** Les questions fermées (ce discours m'est-il destiné, l'étape est-elle terminée, cette action est-elle risquée, le plan est-il obsolète) sont confiées à un backend de décision typé : OpenAI Decisions, sortie structurée depuis n'importe quel fournisseur, TypeSafe, ou une heuristique hors ligne.
- **Modèles temps réel et computer-use.** OpenAI Realtime, Gemini Live et Gemini Computer Use sont pris en charge.
- **Mode Live (aperçu).** Une session vocale et visuelle toujours active : un seul modèle temps réel vous écoute, observe l'écran et agit via des outils pendant que vous parlez. Voir [Mode Live (aperçu)](#mode-live-aperçu).
- **Six horloges.** Chaque action journalise les temps d'observation, de transport, d'inférence, de répartition (`dispatch`), de réponse de l'application et de retour dans un fichier JSONL local. `freefall replay` affiche le tableau ; `freefall bench` mesure la latence de capture et du fournisseur.
- **Serveur MCP.** `freefall mcp` permet à d'autres agents (Claude Code, Codex, Cursor) d'observer l'écran, de démarrer des tâches et d'envoyer des commandes à travers la même barrière de sécurité. Voir [L'utiliser depuis d'autres agents (MCP)](#lutiliser-depuis-dautres-agents-mcp).
- **Serveur brain.** `freefall serve` exécute le planificateur, le modèle de décision, la barrière de sécurité et la liste des tâches derrière un WebSocket local. L'application macOS lui envoie les images et l'audio.
- **Sans vous gêner.** L'application agit en mode Background par défaut et ne demande confirmation qu'avant d'envoyer, supprimer, payer ou saisir un mot de passe. Deux appuis sur Esc arrêtent tout. La ligne de commande reste en mode simulation (`dry-run`) sauf si vous passez `--live`. Voir [Sécurité](#sécurité).

## Ligne de commande

`make app` (ou `make brain-only` pour ignorer l'application) place la commande `freefall` dans `.venv`. Pour installer manuellement à la place :

```bash
python3 -m venv .venv
source .venv/bin/activate
pip install -e ".[dev]"            # add ,voice for the microphone: ".[dev,voice]"
```

Pour la ligne de commande uniquement, accordez Enregistrement de l'écran, Accessibilité et Surveillance de l'entrée au terminal depuis lequel vous la lancez (l'application Mac en a besoin sur Freefall elle-même), puis vérifiez votre configuration. `doctor` affiche les autorisations du terminal et celles de Freefall.app, les clés API qu'il détecte (les noms uniquement, jamais les valeurs), le modèle sélectionné et si sa clé est disponible (ici et dans l'application), ainsi que les modèles qui répondent, puis liste ce qu'il faut corriger en termes simples, avec la page exacte des Réglages Système à ouvrir :

```bash
freefall doctor
```

Simulation (`dry run`) sur votre vrai écran. Elle affiche les commandes et les événements système qu'elles provoqueraient, et n'injecte rien :

```bash
export OPENROUTER_API_KEY=...       # and OPENAI_API_KEY for the decision model
freefall run --dry-run --text "search for Jev in the browser" \
  --provider openrouter:anthropic/claude-haiku-5.5 --decider openai:gpt-6-luna
```

Lorsque la simulation vous convient, passez en direct. Freefall vous demande d'abord de confirmer. Appuyez sur **Esc deux fois** en moins d'une seconde pour tout arrêter ; toucher la souris ou le clavier met l'agent en pause.

```bash
freefall run --live --text "search for Jev in the browser" \
  --provider openrouter:anthropic/claude-haiku-5.5 --decider openai:gpt-6-luna
```

Parlez au lieu de taper :

```bash
freefall run --voice --provider gemini:gemini-3.1-flash-lite           # microphone
freefall run --voice-file hello.wav --provider gemini:gemini-3.1-flash-lite
freefall run --voice-file hola.wav --stt whisper-local --stt-language es   # voice stays on this Mac (below)
freefall replay runs/                                                  # timing table of the last run
```

### Voix qui reste sur votre Mac

`--stt whisper-local` (dans l'application : Settings > Voice > « Voice stays on this Mac ») convertit la parole en texte sur un serveur Whisper sur ce Mac. Freefall envoie l'audio uniquement vers une adresse de bouclage littérale (`127.0.0.1` ou `::1`), ne suit jamais de redirection, ignore les réglages proxy pour cet appel et n'envoie aucune clé. Le mode Live est refusé tant qu'il est activé, car Live diffuse le microphone vers son modèle. Le texte de votre requête continue d'être envoyé au modèle que vous avez choisi. Aucun modèle n'est inclus ; installez le serveur une fois (testé avec whisper.cpp v1.9.5, commit `d1be6fde11ac6e0407606b4e42fe72d34add8037`) :

```bash
git clone --depth 1 --branch v1.9.5 https://github.com/ggml-org/whisper.cpp
cmake -S whisper.cpp -B whisper.cpp/build -DCMAKE_BUILD_TYPE=Release -DWHISPER_BUILD_SERVER=ON -DWHISPER_SDL2=OFF -DWHISPER_CURL=OFF
cmake --build whisper.cpp/build -j 8 --target whisper-server
curl -L --fail -o whisper.cpp/models/ggml-base.bin \
  https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base.bin
shasum -a 256 whisper.cpp/models/ggml-base.bin   # 60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe
whisper.cpp/build/bin/whisper-server --host 127.0.0.1 --port 8178 \
  --inference-path /v1/audio/transcriptions -l auto -m whisper.cpp/models/ggml-base.bin
freefall doctor --stt whisper-local --stt-language es   # does the local server answer?
```

Utilisez un modèle multilingue (pas `.en`) pour les autres langues, et `-l auto` (la valeur par défaut du serveur est l'anglais). Autre port : `FREEFALL_WHISPER_LOCAL_BASE_URL=http://127.0.0.1:PORT/v1`. `--stt-language` accepte un code ISO 639-1 (`es`, `fr`, `de`, `pt-BR`, `ar`, `hi`, `zh`, `ja`, `ko`, `ru`...).

Les notes par application sont des instructions que le modèle suit dans une seule application. Elles ne sont envoyées avec une requête que lorsque cette application est la cible ou au premier plan, jamais pour les autres applications, et elles ne désactivent jamais les confirmations. Jusqu'à 10 applications, 5 notes chacune ; stockées dans `~/.freefall/app-notes.json`. Dans l'application : Settings > Privacy > Notes for one app, qui liste les applications en cours d'exécution sous les noms donnés par votre Mac (ainsi sur un Mac français, Mail apparaît comme Courrier). Définissez `app_notes = false` dans la configuration pour ne jamais les envoyer :

```bash
freefall notes add Mail "Sign emails with 'Best, Sam'"
freefall notes                                                         # list them
freefall notes remove Mail                                             # or: freefall notes clear
```

## Mode Live (aperçu)

Le mode Live maintient un modèle multimodal temps réel connecté : il vous écoute en continu, voit l'écran à mesure qu'il change (environ une image par seconde pendant que vous parlez, moins au repos) et agit via des appels d'outils pendant que vous parlez encore. Il est distinct du drapeau `--live`, qui désactive uniquement le mode simulation (`dry-run`).

- **Outils.** `act` exécute des lignes de commande, `find` résout une cible décrite à partir de l'arbre d'accessibilité de l'application cible en premier puis se rabat sur un modèle de repérage (`grounding`), `check` demande au modèle de décision si quelque chose est terminé, `say` affiche du texte dans la bulle de dialogue, et `task` délègue les tâches plus longues en plusieurs étapes au planificateur habituel.
- **Même sécurité.** Chaque action passe par la même barrière que le reste de Freefall : confirmation pour les envois, suppressions, paiements et identifiants, les modes Dry-run, Background et Drive, et deux appuis sur Esc. Les coordonnées brutes ne sont acceptées qu'à proximité de quelque chose renvoyé par `find`.
- **Confidentialité.** Live diffuse votre voix et l'intégralité de l'écran vers le modèle Live tant qu'il est activé. En mode Private, seule l'application que vous choisissez est capturée et lue : les recherches d'accessibilité ne lisent que cette application et tout ce qui se trouve hors de ses fenêtres est masqué sur les images. Les valeurs des champs de mot de passe ne sont jamais lues dans aucun des deux modes.
- **Fournisseurs.** `live_provider` dans `freefall.toml` : `gemini-live:<model>` (par défaut) ou `openai-realtime:<model>`. `qwen:<model>` (Qwen Omni realtime) est expérimental et non testé : la CLI peut l'utiliser, mais l'application ne le propose jamais. `fake:fixture` s'exécute hors ligne pour les tests.

Activez-le avec **Live** dans la fenêtre contextuelle (`popover`) de l'application, ou sans interface avec `app/build/freefall-client connect --target-app FixtureApp --mode background --live`. Le client sans interface n'envoie aucun audio microphone : Live voit l'écran mais ne vous entend pas, il sert donc aux tests et aux benchmarks, et sa superposition optionnelle n'affiche jamais Listening. Pour parler à Live, utilisez l'application. `freefall bench live` compare le mode Live avec la boucle du planificateur sur `FixtureApp`. Il rapporte les exécutions, le taux de réussite ainsi que les latences médiane et p95. Pour la première action, il décompose également le temps en : de la capture à la réponse du modèle, de la réponse du modèle à l'entrée postée, et de l'entrée postée au résultat reçu. Ajoutez `--clients headless,overlay` pour exécuter les mêmes requêtes avec la superposition du compagnon affichée par l'application. Chaque exécution, échecs inclus, est enregistrée dans `results.json`.

Le mode Live est un aperçu. Les résultats avec de vrais modèles sont encore en cours de mesure, et le backend OpenAI Realtime n'a pas encore été testé avec l'API en direct.

## L'application macOS

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/freefall-app-popover-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="assets/freefall-app-popover-light.png">
    <img src="assets/freefall-app-popover-light.png" alt="La fenêtre contextuelle de barre des menus Freefall : un champ pour demander une action à Freefall avec une indication Contrôle-Espace, le sélecteur de mode Dry-run, Background et Drive, et une tâche en cours, Search for Jev, avec ses étapes terminées, une étape Press Search en attente de 3 secondes, et un bouton Stop." width="360">
  </picture>
  <img src="assets/freefall-app-onboarding-light.png" alt="Assistant de configuration Freefall, étape 4 sur 6 : Choisir un modèle, avec un menu de fournisseur, le nom du modèle, un champ pour coller la clé dans le trousseau et un lien pour utiliser le modèle Demo à la place." width="440">
</p>

Freefall pour Mac est une application de barre des menus dans `app/` (Swift, macOS 14 ou ultérieur). Elle capture l'écran, le diffuse avec votre voix vers le cerveau Freefall et exécute les commandes du cerveau. Compilez-la avec les Command Line Tools ; Xcode n'est pas nécessaire.

```bash
make app                             # .venv brain + app/build/Freefall.app, ad-hoc signed
make app-debug                       # same with a faster debug build
```

Chaque compilation ad hoc possède une nouvelle signature, et macOS lie Enregistrement de l'écran, Accessibilité, Surveillance de l'entrée et Microphone à celle-ci : après une recompilation, ces autorisations cessent donc silencieusement de fonctionner (Réglages Système les affiche toujours activées, mais pour l'ancienne compilation). Si vous recompilez souvent, utilisez `make app-stable` : cette commande crée une identité de signature auto-signée dans son propre trousseau lors de la première exécution (`app/scripts/local-identity.sh`) et signe chaque compilation ultérieure avec celle-ci, de sorte que les autorisations accordées une fois sont conservées. L'identité reste sur votre Mac et n'est pas un identifiant développeur (Developer ID). Passer d'une installation existante ad hoc à `make app-stable` nécessite une dernière série d'autorisations.

Lorsque rien ne répond à l'URL du cerveau (`ws://127.0.0.1:8765/v1/session` par défaut), l'application démarre le cerveau depuis le `.venv` de ce dossier (ou avec `uv run`) en utilisant le modèle que vous avez choisi, et l'arrête lorsque vous quittez. La clé que vous collez dans l'assistant de configuration ou les Réglages est stockée dans votre trousseau de session (Keychain) et transmise uniquement à ce processus de cerveau, via son environnement : jamais sur le réseau, jamais dans des fichiers ni dans des journaux. Enregistrer une clé ou choisir un autre modèle redémarre ce cerveau, afin qu'une clé collée fonctionne immédiatement. S'il manque quelque chose, la fenêtre contextuelle indique quoi exécuter. Le journal du cerveau est `~/Library/Logs/Freefall/brain.log`.

Pour exécuter le cerveau vous-même (autre port, machine distante, vos propres clés depuis l'environnement), démarrez-le en premier et l'application l'utilisera tel quel, ou désactivez « Start the brain automatically » dans les Réglages. Les clés enregistrées dans l'application ne sont pas envoyées à un cerveau que vous avez démarré ; exportez-les avant `freefall serve` :

```bash
freefall serve --provider openrouter:anthropic/claude-haiku-5.5 --decider openai:gpt-6-luna
```

**Parler : maintenez ⌃Space** (Contrôle et Espace) depuis n'importe quelle application, et relâchez lorsque vous avez terminé. La valeur par défaut est ⌃⇧Space (Contrôle+Maj+Espace) sur un Mac ayant plusieurs dispositions de clavier, car macOS change la source de saisie sur ⌃Space dans ce cas. Ou écrivez dans la fenêtre contextuelle. Le raccourci est affiché sur le dernier écran de l'assistant de configuration, sous le champ de requête de la fenêtre contextuelle et dans Settings > Shortcuts. Avant d'avoir une clé de modèle, essayez une commande instantanée telle que « scroll down » depuis la simulation de l'assistant.

Si les courts extraits vocaux (`push-to-talk`) sont transcrits dans la mauvaise langue, ajoutez un code de langue ISO 639-1 (tel que `fr` pour le français ou `zh` pour le chinois) au niveau racine de `~/.config/freefall/config.toml` :

```toml
stt_language = "fr"
```

Redémarrez le cerveau pour que le changement prenne effet (quittez et rouvrez l'application si elle démarre le cerveau pour vous). Pour un cerveau que vous démarrez vous-même, vous pouvez aussi définir `FREEFALL_STT_LANGUAGE=fr`. Le code est envoyé à la reconnaissance vocale (OpenAI, Groq, serveur compatible, whisper-local ou Gemini) et indique au planificateur comment vous lire ; le mode Live détecte la langue automatiquement. Laissez ce paramètre non défini ou vide pour conserver la détection automatique de la langue.

Le modèle embarqué Canary utilise ce réglage pour l'anglais (`en`), le français (`fr`), l'allemand (`de`) et l'espagnol (`es`). Avec `auto` ou une autre langue, Canary conserve sa préférence linguistique habituelle. Les modèles embarqués Parakeet et Whisper continuent de détecter la langue automatiquement.

**Autorisations.** L'assistant de configuration vous guide à travers chacune d'elles et ouvre la bonne page des Réglages Système.

| Autorisation | Pourquoi |
|---|---|
| Screen Recording | images pour le modèle |
| Accessibility | appuyer sur des boutons, cibler des champs et insérer du texte ; envoyer des entrées ; détecter quand vous touchez la souris ou le clavier |
| Microphone | appui pour parler, ouvert uniquement lorsque le raccourci pour parler (⌃Space par défaut) est maintenu |
| Input Monitoring | uniquement si macOS refuse le capteur d'entrée en lecture seule sans celle-ci |

Si la capture d'écran ne peut pas démarrer, la superposition indique pourquoi. Vérifiez Screen Recording pour Freefall dans Réglages Système > Confidentialité et sécurité ; après l'avoir accordé, quittez et rouvrez Freefall, car macOS n'applique l'autorisation qu'au lancement suivant. En mode Private, sélectionnez une application et gardez sa fenêtre visible sur le bureau actuel, puis reconnectez-vous. Le mode Private ne bascule jamais vers le partage de tout votre écran.

**Quatre modes.** Choisissez-en un dans la fenêtre contextuelle.

<p align="center">
  <img src="assets/freefall-feature-modes.png" alt="Trois modes. Dry-run montre ce qu'il ferait et ne clique sur rien. Background agit dans l'application cible sans bouger votre pointeur. Drive utilise votre vraie souris et votre vrai clavier, et vous bougez pour reprendre la main. Esc deux fois arrête tout.">
</p>

| Mode | Ce qu'il fait | Votre pointeur | Quand vous touchez la souris ou le clavier |
|---|---|---|---|
| Dry-run | Planifie l'entrée et montre le compagnon sur la cible. N'envoie rien. | intact | la commande en cours s'arrête |
| Background (par défaut dans l'app) | Agit dans l'application ciblée via Accessibilité (appui, focus, insertion de texte), sinon envoie l'entrée à cette application uniquement. Une autre application peut rester au premier plan. | ne bouge jamais | rien : continuez à travailler dans d'autres applications |
| Drive | Utilise la vraie souris et le vrai clavier, comme une personne. Nécessite « Allow Drive mode » dans les Réglages. | bouge | vous reprenez la main : la commande s'arrête et les touches/boutons maintenus sont relâchés |
| Guide | Répond à « comment faire... ? » à voix haute, puis déplace le compagnon au bon endroit avec une étiquette et peut entourer, surligner ou tracer une flèche. Ne clique ni n'écrit jamais : l'application refuse toute commande d'action dans ce mode. | ne bouge jamais | rien : vous êtes censé suivre les indications |

En modes Drive et Dry-run, bouger la souris ou taper peut interrompre une requête pendant que le modèle planifie encore. Utilisez l'invite de confirmation normalement lorsque Freefall demande une approbation.

Dans tous les modes, **Esc deux fois** en moins d'une seconde arrête tout. Les actions qui nécessitent votre confirmation affichent une pastille de compte à rebours avec Cancel et Now :

<p align="center">
  <img src="assets/freefall-app-confirm-light.png" alt="Une pastille de confirmation au-dessus d'une fenêtre Directory : Press Search in 30 seconds, avec les boutons Cancel et Now, pendant que le compagnon Freefall en pause attend sur le bouton Search." width="600">
</p>

Le compagnon montre ce que fait Freefall en un coup d'œil :

<p align="center">
  <img src="assets/freefall-app-states-dark.png" alt="Le compagnon Freefall dans sept états : Idle suit votre curseur, Listening affiche des anneaux qui suivent votre voix, Thinking scintille, Working vole et laisse une traînée, Paused est ambre et immobile, Error tremble une fois avec un message simple, Done a atterri et vérifié.">
</p>

En mode Background, Freefall vérifie que Cmd+A a bien sélectionné l'intégralité du champ texte avant d'en remplacer le contenu.

Le mode Background est testé de bout en bout avec `FixtureApp`, une petite application de test incluse dans le paquet : Freefall a saisi du texte dans son champ de recherche et appuyé sur Search, l'étiquette de résultat a renvoyé « Results for Jev » via Accessibilité, et l'application au premier plan est restée la même.

Pour les scripts et la CI, il existe un client sans interface avec la même pile technique et sans UI :

```bash
app/build/freefall-client doctor           # permissions, displays, keyboard layout
app/build/freefall-client connect --brain ws://127.0.0.1:8765 --mode background --target-app FixtureApp
```

Les tests Swift s'exécutent hors ligne (sans capture, sans microphone, sans entrée envoyée ; un test démarre le cerveau depuis `.venv` sur un port local libre lorsqu'il existe) :

```bash
cd app && ./scripts/test.sh                # use this rather than plain `swift test` with only the Command Line Tools
```

## L'utiliser depuis d'autres agents (MCP)

`freefall mcp` expose MCP sur stdio. Pour HTTP, définissez `FREEFALL_MCP_TOKEN` sur un secret aléatoire généré avec `openssl rand -hex 32`, démarrez `freefall mcp --http 127.0.0.1:8766`, et envoyez `Authorization: Bearer <token>` à chaque requête vers `http://127.0.0.1:8766/mcp`. Placez vos clés de fournisseur dans l'environnement où démarre le serveur. Si un client ne trouve pas `freefall`, utilisez le chemin complet renvoyé par `command -v freefall`.

Claude Code :

```bash
claude mcp add freefall -- freefall mcp
```

Codex (`~/.codex/config.toml`) :

```toml
[mcp_servers.freefall]
command = "freefall"
args = ["mcp"]
```

Cursor (`.cursor/mcp.json`) :

```json
{ "mcpServers": { "freefall": { "command": "freefall", "args": ["mcp"] } } }
```

Outils :

| Outil | Ce qu'il fait |
|---|---|
| `freefall_observe` | Dernière image d'écran avec étiquette, mode et tâches |
| `freefall_run_task` | Démarre une tâche (`text`, `mode`, `provider` et `decider` optionnels) ; renvoie un identifiant de tâche |
| `freefall_task_status`, `freefall_tasks` | Suit une tâche ou liste les tâches |
| `freefall_act` | Envoie des lignes de commande, validées et passées par la barrière de sécurité |
| `freefall_decide` | Pose des questions typées au modèle de décision à propos de l'image actuelle |
| `freefall_point` | Confie une étape souris (`Click the "Apply" button`) à la voie pointeur optionnelle |
| `freefall_stop` | Arrête le planificateur et annule les commandes en attente |
| `freefall_set_mode` | Bascule entre `dry-run`, `background`, `drive` et `guide` lorsque l'agent est inactif |

Exécutez `freefall serve` avec l'application connectée et le serveur MCP pilote l'application via le même cerveau. Sans application connectée, il capture l'écran lui-même et fonctionne uniquement en mode `dry-run`.

## Utiliser n'importe quel modèle

| Chaîne fournisseur | Utilise |
|---|---|
| `openai:<model>` | API OpenAI Responses, en streaming |
| `openai-realtime:<model>` | OpenAI Realtime via WebSocket |
| `anthropic:<model>` | API Anthropic Messages, en streaming |
| `gemini:<model>` | Google Gemini, en streaming |
| `gemini-live:<model>` | API Gemini Live (audio et images en entrée) |
| `gemini-computer-use:<model>` | Gemini Computer Use, actions converties en commandes |
| `openrouter:<model id>` | n'importe quel modèle sur OpenRouter, ex. `openrouter:anthropic/claude-haiku-5.5` |
| `deepseek:<model>` | DeepSeek Chat Completions, en streaming sans réflexion (`thinking off`), ex. `deepseek:deepseek-flash` (`deepseek-v4-pro` ne peut pas lire les images) |
| `ollama:<model>`, `lmstudio:<model>`, `vllm:<model>`, `openai-compatible:<model>` | serveurs locaux ou auto-hébergés |
| `chatgpt:` ou `chatgpt:<model>` | votre abonnement ChatGPT, sans clé API : exécute la CLI Codex que vous avez installée et connectée (`codex login`), verrouillée (sans shell, applications, recherche web ni serveurs MCP, lecture seule, éphémère) sur un seul outil qui renvoie des lignes de commande. Dans l'application : Settings > Models > Use my ChatGPT plan |

Modèles de décision (`--decider`) : `openai:gpt-6-luna` (API OpenAI Decisions), `structured:<provider string>` (réponses JSON depuis n'importe quel fournisseur ci-dessus), `jev` (TypeSafe), `jev:openrouter:typesafe/jev-1.14` (Jev via l'API Decisions d'OpenRouter, même clé OpenRouter que le planificateur), `nemotron` (NVIDIA Nemotron 3.5 Decision 8B sur votre propre serveur vLLM ou SGLang, sans clé, texte uniquement : les images ne sont pas envoyées, la barrière de sécurité conserve son contrôle hors ligne comme seuil minimal, une réponse malformée ou vide demande confirmation au lieu d'exécuter, et l'outil `check` du mode Live ainsi que `decide` de MCP ne fonctionnent pas ; `FREEFALL_NEMOTRON_BASE_URL`, par défaut `http://127.0.0.1:8000/v1`), `local` (heuristiques hors ligne, utilisé lorsqu'aucune clé n'est définie).

Avec `run --voice`, Freefall continue d'écouter si la reconnaissance vocale échoue ou si le modèle de décision ne peut pas savoir si vous vous adressiez à lui. En attendant la première requête, il signale chaque type d'échec une fois et vous renvoie vers `--stt` ou `--decider`.

Avec `run --voice-file`, le modèle de décision vérifie si vous vous adressiez à Freefall. Si le modèle ne donne aucune réponse, Freefall ignore cet énoncé et continue d'écouter. Lorsque le fichier se termine sans requête acceptée, la commande quitte avec le code 3 si la transcription ou une décision a échoué, ou le code 1 en cas de silence ou de parole de fond uniquement.

Reconnaissance vocale (`--stt`) pour l'appui pour parler : `openai:gpt-4o-mini-transcribe` par défaut, `deepseek:asr`, `gemini:<model>`, ou sur cet ordinateur, sans clé (tableau ci-dessous). `freefall serve` et l'application utilisent `deepseek:asr` automatiquement lorsque DeepSeek est le modèle choisi et qu'aucune clé OpenAI n'est définie.

| Modèle | Téléchargement | Notes |
|---|---|---|
| `parakeet:v3` | 670 MB | recommandé, 25 langues européennes |
| `canary:180m-flash` | 580 MB | anglais, français, allemand ou espagnol, sélectionné via `stt_language` ou la préférence système |
| `whisper:small` | 250 MB | 99 langues, moins bon sur les mots isolés |
| `whisper:turbo` | 1.1 GB | 99 langues, lent sur les Mac Intel |

Dans l'application, téléchargez et sélectionnez un modèle dans Settings > Voice. Depuis la ligne de commande : `freefall speech-model install parakeet:v3`, puis `freefall serve --stt parakeet:v3`. Le moteur vocal (ONNX Runtime, environ 121 MB) est fourni avec Freefall.dmg ; une installation depuis les sources l'ajoute lorsque son Python est 3.12 ou 3.13 (`make app`, ou `pip install -e '.[local-stt]'`). Aucun paquet Python n'est installé ultérieurement : Settings > Voice télécharge uniquement le modèle. Tant qu'un modèle de ce tableau est utilisé, votre voix reste sur ce Mac et le mode Live reste désactivé. Les fichiers proviennent de Hugging Face, épinglés à une révision et vérifiés par SHA-256 ; une copie déjà téléchargée par Handy est réutilisée. Ensuite, la transcription est hors ligne. Parakeet et Canary sont développés par NVIDIA (CC BY 4.0), Whisper par OpenAI ; les fichiers ONNX sont fournis par istupakov et onnx-community.

Pour supprimer un modèle téléchargé, exécutez `freefall speech-model remove <model>`, par exemple `freefall speech-model remove parakeet:v3`. Si Windows indique qu'un fichier est en cours d'utilisation, fermez le programme qui utilise le modèle et réessayez. La commande affiche `missing` une fois le dossier du modèle supprimé.

Les clés sont lues depuis les variables d'environnement (`OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, `GEMINI_API_KEY`, `OPENROUTER_API_KEY`, `DEEPSEEK_API_KEY`, ...) au moment de l'appel et ne sont jamais écrites sur le disque. Utilisez un autre nom de variable avec `--key-env anthropic=MY_CLAUDE_KEY`. Voir `.env.example`.

Voie pointeur (optionnelle) : avec `FREEFALL_POINTER=dexter` et `FREEFALL_DEXTER_URL=ws://host:port/ws` pointant vers un serveur Dexter-1 actif, le planificateur peut écrire `point "Click the \"Apply\" button"` et un petit modèle pointeur trouve la cible. Les clics, défilements et glisser-déposer qu'il renvoie passent par la même barrière de sécurité et les mêmes modes. Il ne voit que les images de l'application ciblée par le client. Sur un M1 Pro (MLX), une étape prend environ 0,95 s ; un GPU de classe 4090 est conçu pour environ 0,13 s. `freefall doctor` vérifie la connexion. Le texte de l'instruction et les images de l'application sont envoyés à ce serveur : pour un serveur distant, utilisez `wss://` ou un tunnel SSH et définissez `DEXTER_SERVER_KEY` (serveur) et `FREEFALL_DEXTER_KEY` (Freefall) ; `ws://` vers un autre hôte est refusé sauf si `FREEFALL_DEXTER_ALLOW_CLEARTEXT=1`.

## Pourquoi il semble si rapide

- **Écran continu plutôt que captures tour par tour.** Les images arrivent au fur et à mesure que l'écran change, de sorte que le planificateur dispose toujours d'une image récente sans attendre une étape de capture.
- **Commandes envoyées ligne par ligne.** Le premier clic s'exécute pendant que le modèle écrit encore la deuxième ligne.
- **Jugements rapides sur un modèle de décision.** Les questions oui/non et à choix unique vont vers un modèle conçu pour elles au lieu du planificateur. Sur une capture d'écran, cinq jugements typés ont pris 736 ms sur l'API OpenAI Decisions contre 2 619 ms jusqu'au premier texte sur l'API Responses (exécution unique, pas un benchmark).
- **Contrôles de risque superposés au streaming.** Chaque commande est évaluée dès que sa ligne arrive, afin que la sécurité n'attende pas la totalité de la réponse.

### Latence

Entre le relâchement des touches pour parler et la première action acquittée, 20 exécutions chacune sur un Apple M1 Pro, hors ligne, avec une application simulée qui acquitte en 20 ms :

| Requête | Freefall seul (le modèle répond aussitôt) | Avec les temps mesurés des modèles |
|---|---:|---:|
| Commande instantanée (« scroll down »), sans modèle | 23 ms p50, 27 ms p95 | 24 ms p50, 33 ms p95 |
| Saisir dans un champ (commande d'élément) | 46 ms p50, 56 ms p95 | 1 232 ms p50, 1 408 ms p95 |
| Cliquer sur un pixel (attend la décision de sécurité) | 45 ms p50, 49 ms p95 | 1 678 ms p50, 1 816 ms p95 |

Le modèle ajoute son temps jusqu'au premier token : 1,2 s en médiane pour Gemini 3.1 Flash Lite via OpenRouter lors de nos tests en direct. Un clic sur pixel attend aussi une décision de sécurité, environ 0,4 s en médiane sur l'API OpenAI Decisions ; saisir une ligne simple dans un champ texte ordinaire est en revanche vérifié localement, en quelques microsecondes. La reconnaissance vocale n'est pas incluse : ajoutez le temps du modèle vocal que vous choisissez. Le mode Live (Gemini Live par défaut) entend, voit et répond dans une seule session et n'est pas inclus dans ces chiffres. Exécutions brutes et tableaux complets : [BENCHMARKS.md](BENCHMARKS.md), « Push to talk ».

Mesuré de la fin de la parole jusqu'au retour visuel, la première action et la première réponse : [BENCHMARKS.md](BENCHMARKS.md). Le benchmark s'exécute hors ligne sans modèle ni réseau (`make bench-speed`), et la page est générée à partir des exécutions brutes validées.

## Comparatif

<p align="center">
  <img src="assets/freefall-feature-compare.png" alt="Freefall comparé aux deux produits du tableau ci-dessous sur l'open source, les modèles, les plateformes et le prix. Freefall : MIT, n'importe quel modèle, macOS, gratuit hormis votre consommation de modèles.">
</p>

| | Freefall | OpenAI Skydive | HeyClicky |
|---|---|---|---|
| Open source | Oui, MIT | Non | Non (un ancien instantané MIT existe) |
| Modèles | Tous : OpenAI, Anthropic, Gemini, OpenRouter, local | OpenAI uniquement | Choisis par le fournisseur |
| Plateformes | macOS, Windows et Linux (Windows et Linux en aperçu) | macOS | macOS et Windows |
| Prix | Gratuit, vous payez votre consommation de modèles | ChatGPT Pro, à partir de 100 $ par mois | Offre gratuite, forfaits à 20 $ et 100 $ |

Détails des autres produits en décembre 2026.

## Grammaire des commandes

```
move X Y            click X Y [left|right|middle] [xN]     double X Y
drag X1 Y1 X2 Y2    scroll X Y DX DY                        type "text"
press KEY[+KEY]     hold KEY | release KEY                  wait MS
hold mouse [left|right|middle] | release mouse
inspect X Y W H     say "short spoken reply"                done "summary"
task add "..." | task activate ID | task done ID | note "..."
point "Click the \"Apply\" button"   (pointer lane, when configured)
press #N            type #N "text"      focus #N             (accessibility element N)
open "Safari"       open "Downloads"                        (open an app or a folder)
open "https://example.com"   open "mailto:hello@example.com"  (Mac app, web page or mail draft)
point X Y ["label"] | point #N ["label"]                     (Guide mode: show, never act)
circle X Y R        arrow X1 Y1 X2 Y2   highlight X Y W H    clear   (ink on the overlay)
```

**Commandes instantanées.** Ces requêtes ignorent le modèle : le cerveau les associe en premier et envoie les lignes ci-dessus à travers la même barrière de sécurité et le même mode.

| Dire ou écrire | Exécute |
|---|---|
| scroll up / down [N], scroll down a bit | `scroll` au niveau du pointeur (appui pour parler) ou au centre de l'écran |
| next tab, previous tab | `press control+tab`, `press control+shift+tab` |
| zoom in, zoom out | `press cmd+=`, `press cmd+-` |
| press cmd+t, press return | `press ...` |
| click, double click, right click | au niveau du pointeur lorsque vous relâchez le raccourci pour parler (⌃Space par défaut) |
| type hello, type "see you at 5, ok" | `type "..."` (mettez entre guillemets le texte qui ressemble à une tâche) |
| open Safari, open the Downloads folder | `open "..."` : Background ouvre sans prendre le focus, Drive place au premier plan, Dry-run vérifie seulement le nom |
| open example.com, open github.com/trending | L'application Mac ajoute `https://` à un domaine nu disposant d'un vrai TLD et l'ouvre dans le navigateur par défaut. Un point final prononcé est supprimé (« Open Amazon.com. ») ; un nom d'application tel que « Open Notes. » ouvre quand même l'application. Le mode Private requiert le navigateur partagé. |
| open mailto:hello@example.com?subject=Hello%20there | Crée un brouillon dans l'application mail par défaut. Seuls `subject` et `body` sont pris en charge. Le mode Private refuse les brouillons mail. |
| again, a little more | répète le dernier défilement (ou la moitié) dans les 15 secondes |

Sur macOS, `open` peut utiliser le nom d'affichage localisé d'une application même lorsque le Mac utilise une autre langue. Après avoir essayé les noms de fichiers et les applications en cours d'exécution, Freefall vérifie les noms et identifiants de paquet (`bundle identifiers`) dans les dossiers Applications habituels. Un nom traduit ne l'emporte jamais sur le nom de fichier, l'identifiant de paquet ou le nom Info.plist d'une autre application. Si plusieurs applications installées correspondent au même niveau, rien ne s'ouvre : utilisez le nom de fichier exact ou l'identifiant de paquet. En mode Private, `open` n'ouvre toujours que l'application partagée, quel que soit son nom utilisé.

Les coordonnées sont des pixels de capture d'écran ; l'exécuteur les convertit en points d'écran. Lorsque l'application se limite à une application cible, chaque tour liste aussi les éléments d'accessibilité de cette application sous forme de `#N`, et le modèle peut agir sur un élément par son numéro au lieu de deviner des pixels. L'application revérifie l'élément juste avant d'agir et refuse s'il a changé.

Pour les modèles qui utilisent une grille 0–1000, Guide met à l'échelle chaque point d'un trait de stylo ou de marqueur sur la capture d'écran. Il découpe les limites des cadres, surlignages, ellipses et marques de gomme au cadre de l'image. Si les deux extrémités d'une ligne ou d'une flèche tombent sur un même pixel, Guide la rejette.

## Ce qui quitte votre ordinateur

Lorsque Freefall fonctionne, il diffuse votre écran vers le modèle que vous choisissez, comme les autres agents d'écran. La première fois, un écran l'indique clairement avant l'envoi de la moindre image : « Freefall sends your screen, your voice and the text of the app you are using to <provider>, while it is running. » Vous l'acceptez une fois. Pendant la connexion, la barre des menus indique ce qui va où : « Screen → OpenAI » pendant qu'il travaille pour vous, « Shared with OpenAI when you ask » au repos, et « OpenRouter (Google model) » lorsqu'un routeur relaie votre requête.

Les aperçus Windows et Linux font la même chose dans le terminal. Une exécution avec `--text` affiche les services hébergés signalés par le cerveau et attend Entrée avant la première image ; `--yes` accepte en ligne de commande. La réponse est enregistrée dans `~/.freefall/client-consent.json`, et une exécution nommant un service que vous n'avez pas accepté redemande confirmation. Une exécution sans `--text` vérifie uniquement la connexion et n'envoie aucune image. `--fake` envoie une image de test, jamais votre écran, et ne demande pas confirmation.

| Quoi | Écran entier (par défaut) | Mode Private (une application) |
|---|---|---|
| Images d'écran | Chaque fenêtre sur l'écran que vous utilisez | Fenêtres de cette application uniquement, le reste en noir |
| Voix | Tant que vous maintenez le raccourci pour parler (⌃Space par défaut), ou toujours lorsque Live est activé | Idem |
| Texte d'accessibilité | L'application sur laquelle l'agent agit ; jamais les champs de mot de passe | Cette application uniquement ; jamais les champs de mot de passe |

| Qui le reçoit | Quoi | À quelle fréquence |
|---|---|---|
| Votre modèle (OpenRouter, OpenAI, Anthropic, Google, DeepSeek) | Dernière image, tâche, texte d'accessibilité, vos notes pour l'application utilisée | Une fois par tour de planification |
| Modèle Live (Google par défaut, ou OpenAI) | Voix et écran | Tant que Live est activé : environ 1 image par seconde pendant que vous parlez |
| DeepSeek, si c'est votre modèle, qu'aucune clé OpenAI n'est enregistrée et qu'aucun modèle vocal sur ce Mac n'est sélectionné | Audio d'appui pour parler | Par appui pour parler |
| OpenAI, si sa clé est enregistrée | Audio d'appui pour parler, sauf si un modèle vocal sur ce Mac est sélectionné ; l'action et l'image pour le contrôle de sécurité | Par appui pour parler ; par clic ou texte saisi |

Un modèle local garde tout sur votre Mac. Settings > Privacy permet de basculer entre l'écran entier et le mode Private.

## Sécurité

Freefall agit pour vous sans vous déranger, et vous pouvez toujours l'arrêter :

- **Background par défaut dans l'application.** Il agit dans vos applications pendant que votre pointeur reste immobile. Dry-run (planifie, n'envoie rien) et Drive (vraie souris et vrai clavier, activation séparée dans les Réglages) sont à un clic. La ligne de commande reste en mode simulation (`dry-run`) sauf si vous passez `--live` et confirmez.
- **Ne demande confirmation qu'avant ce qui est irréversible.** Envoyer un message ou un e-mail, supprimer, effectuer des achats ou paiements et saisir des identifiants demandent d'abord confirmation, tout comme quitter une application et fermer une fenêtre ou un onglet. Settings > Safety désactive ces confirmations ; les connexions, signatures et paiements demandent toujours confirmation, de même que les raccourcis clavier permettant de quitter une application ou de fermer une fenêtre ou un onglet (Cmd+Q et Cmd+W ; sur Windows et Linux Alt+F4, Ctrl+F4, Ctrl+W et Ctrl+Q). La règle de confirmation systématique pour les connexions, signatures et paiements a été livrée dans la v0.3.1 (23 déc. 2026).
- **Esc deux fois arrête tout.** Appuyez deux fois en moins d'une seconde ; les touches maintenues sont relâchées. `--live` refuse de démarrer s'il ne peut pas écouter ce raccourci.
- **Votre entrée a toujours priorité.** Dans la CLI et dans les modes Drive et Dry-run de l'application, bouger la souris ou taper arrête l'agent. En mode Background, vous continuez à travailler dans d'autres applications pendant qu'il agit, et deux appuis sur Esc l'arrêtent toujours. Avec une manette, un pointeur de tête ou un autre pointeur d'assistance, réglez Settings > Safety > Pointer tolerance sur Assistive : la dérive du pointeur ne compte plus comme une reprise en main, tandis qu'un mouvement délibéré, un clic ou une touche le font toujours.
- **Les mots de passe restent à l'écart.** Les valeurs des champs de mot de passe et champs sécurisés ne sont jamais lues ni envoyées. L'application Mac et les clients Windows et Linux X11 masquent en noir la partie visible des applications de gestionnaires de mots de passe (1Password, Bitwarden, KeePassXC, Dashlane, LastPass, Proton Pass, Keychain Access et les fenêtres de mot de passe système) dans les images qu'ils envoient, sauf si vous désactivez cette option. Les popups d'extensions de navigateur et Linux Wayland ne sont pas couverts.
- **Le texte saisi n'est pas journalisé.** Ce que tape Freefall (un mot de passe, un numéro de carte, une réponse) reste en mémoire pour la tâche en cours ; chaque journal et fichier d'historique ne conserve que sa longueur et son type, comme `[typed 12 chars: password]`.
- **Aucune télémétrie.** Les journaux de temps restent sur votre machine dans `runs/`. Les images vont uniquement vers les fournisseurs de modèles que vous choisissez ; utilisez un modèle local si cela ne vous convient pas.
- **MCP reste local.** HTTP se lie à `127.0.0.1` et exige un jeton bearer. Toute personne disposant du jeton peut utiliser le même cerveau et voir les images d'écran. Ne le partagez qu'avec des clients de confiance.

Signalez les vulnérabilités en privé ; voir [SECURITY.md](SECURITY.md).

## FAQ

**Ai-je besoin d'une clé API ?** Pas pour l'essayer : le modèle Demo est scripté et s'exécute hors ligne, et un modèle local via Ollama ne nécessite aucune clé. Pour un usage réel, une seule clé OpenRouter donne accès à la plupart des modèles ; les clés OpenAI, Anthropic et Gemini fonctionnent directement.

**Où vont mes clés ?** L'application les conserve dans votre trousseau de session (Keychain) et transmet celles dont le cerveau a besoin (la clé de votre modèle, celle du modèle Live et celle d'OpenAI pour la voix) au cerveau qu'elle démarre, en tant que variables d'environnement de ce seul processus. Un cerveau que vous démarrez vous-même et la ligne de commande lisent plutôt votre environnement. Les clés ne sont jamais écrites dans des fichiers ni dans des journaux, et les erreurs fournisseur qui répètent une clé sont nettoyées avant d'être affichées ou journalisées.

**Mon point de terminaison compatible Ollama exige une clé Bearer.** Définissez `OLLAMA_API_KEY` dans l'environnement du processus qui démarre le cerveau, et l'URL de la passerelle dans la configuration du cerveau (`~/.config/freefall/config.toml`) :

```toml
[base_urls]
ollama = "http://127.0.0.1:12345/v1"
```

Remplacez l'URL d'exemple par l'URL de votre passerelle ; pour une passerelle sur un autre hôte, utilisez HTTPS. La clé n'est envoyée qu'à cette adresse, et `openai-compatible:<model>` conserve sa propre `OPENAI_COMPATIBLE_API_KEY`. Pour lire la clé depuis une autre variable, nommez-la sous `[keys]`, par exemple `ollama = "OPENAI_COMPATIBLE_API_KEY"`. Le cerveau démarré par Freefall.app ne reçoit que les clés enregistrées dans l'application, qui n'a pas encore de champ de clé Ollama : utilisez un cerveau que vous démarrez vous-même et désactivez « Start the brain automatically » dans Settings > Brain.

**Qu'est-ce qui quitte mon Mac ?** Tout votre écran pendant que Freefall fonctionne (ou les fenêtres d'une seule application en mode Private), votre voix pendant que vous maintenez le raccourci pour parler (⌃Space par défaut) ou pendant que Live est activé, et le texte de l'application que vous utilisez, envoyés aux fournisseurs que vous avez choisis. Voir [Ce qui quitte votre ordinateur](#ce-qui-quitte-votre-ordinateur). Il n'y a aucune télémétrie. Choisissez un modèle local si rien ne doit quitter la machine.

**Va-t-il prendre le contrôle de ma souris ?** Uniquement en mode Drive, que vous devez autoriser dans les Réglages. Dry-run n'envoie rien, et Background agit dans vos applications pendant que votre pointeur reste immobile. Esc deux fois arrête tout dans tous les modes.

**Que signifie `network (cache write failed)` dans `freefall models` ?** La liste est à jour, mais Freefall n'a pas pu l'enregistrer pour un usage hors ligne. Vérifiez que le dossier `catalog` sous votre `data_dir` configuré est accessible en écriture, puis réessayez avec `--refresh`.

**Ai-je besoin de Xcode ?** Non. Les Command Line Tools compilent et testent tout.

**L'application dit qu'elle ne trouve pas son cerveau.** Exécutez `make app` dans le dossier Freefall (cela enregistre où se trouve le cerveau), puis cliquez sur Retry. `make doctor` explique tout autre élément manquant.

**Windows ou Linux ?** Oui, en aperçu. À côté de l'application Mac, la v0.3.1 propose un installateur Windows (un MSI, non signé pour le moment) et une AppImage Linux (X11 et Wayland), sur la [page des versions](https://github.com/walidboulanouar/freefall/releases/latest). Sur les deux, rien n'est capturé ni envoyé avant que vous n'acceptiez les services nommés. Les deux ont encore besoin de tests supplémentaires sur de vraies machines : attendez-vous à quelques imperfections et merci de signaler ce que vous trouvez.

<a id="intel-mac"></a>**Mac Intel ?** Non pris en charge et non testé ; Freefall l'indique clairement au lieu d'échouer. `Freefall-macOS.dmg` est compilé uniquement pour Apple silicon. Une installation depuis les sources (`make app`) s'arrête au paquet `cryptography` : depuis la version 49, il ne fournit plus de wheel prête à l'emploi pour les Mac Intel, donc pip le compile, ce qui nécessite une chaîne d'outils Rust et OpenSSL 3 (macOS ne possède que LibreSSL). Freefall n'épingle pas une ancienne version de `cryptography` car ces versions présentent des avis de sécurité connus. Pour essayer tout de même, à vos risques et périls : installez Rust avec [rustup](https://rustup.rs) et OpenSSL 3 (par exemple la formule Homebrew `openssl@3`), puis exécutez `export OPENSSL_DIR="$(brew --prefix openssl@3)"` et `make app` (la [documentation d'installation de cryptography](https://cryptography.io/en/latest/installation/#building-cryptography-on-macos) donne les détails). D'autres composants peuvent malgré tout ne pas fonctionner sur un Mac Intel.

## Feuille de route

- Téléchargements d'applications signés et notariés, pour ne plus avoir à compiler l'application vous-même.
- Serveur MCP : plus d'outils et cerveaux distants.
- Plus de fournisseurs et de backends de décision.
- Plus de modèles dans les benchmarks. [BENCHMARKS.md](BENCHMARKS.md) présente la réussite des tâches et le temps médian par tâche pour trois planificateurs ainsi que les tests de vitesse hors ligne, avec les exécutions brutes ; les routes Anthropic, Gemini, ChatGPT et Ollama ne sont pas encore mesurées.

## Contribuer

Les pull requests sont les bienvenues. Les tests s'exécutent hors ligne sans réseau et sans entrée réelle. Lisez [CONTRIBUTING.md](CONTRIBUTING.md) pour la configuration et les règles qui garantissent que ce projet reste sûr à exécuter sur les machines des utilisateurs.

**Comment nous examinons les contributions.** Chaque modification est relue par le mainteneur avant d'être intégrée. Depuis le 15 décembre 2026, les pull requests externes ne sont pas fusionnées telles quelles : nous portons la modification dans notre propre arbre avec ses tests, nous mentionnons la pull request dans le commit et nous ajoutons son auteur en co-auteur. Rien n'est intégré tant que `make ci` ne passe pas (tous les tests hors ligne, analyse des secrets, audit des dépendances, politique de workflow). La barrière de sécurité continue de demander confirmation avant les envois, suppressions, achats, paiements et identifiants, et l'absence de réponse signifie non. Détails dans [CONTRIBUTING.md](CONTRIBUTING.md#how-we-review-contributions).

```bash
make test                     # Python tests, then Swift tests (CI runs the same on macOS)
```

## Licence

MIT. Voir [LICENSE](LICENSE).

La voie pointeur optionnelle communique avec [Dexter-1 0.8B](https://huggingface.co/SteelmanLabs/Dexter-1-0.8B) de Steelman Labs, dont le modèle et le [code serveur](https://github.com/Steelman-Labs/dexter) sont sous licence Apache 2.0. Aucun des deux n'est inclus ; vous exécutez le serveur vous-même.
