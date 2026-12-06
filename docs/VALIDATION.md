# Registre de validation

## État courant — 2026-12-06

**Phase 0 validée ; phase 1 en cours.** T1.1–T1.4 validées, dont le shell et ses corrections d'alignement confirmés humainement. CI T1.5 adaptée à la stratégie pragmatique, nouvelle exécution distante à vérifier. Contrôles locaux : check/fmt, Clippy, 30 tests réussis et build debug ; aucune release de phase 1 compilée. La [CI de phase 0](https://github.com/Kotsudes/career-tracket/actions/runs/47650581150) demeure une preuve sur `ab2345a…`, pas sur les changements actuels. Narrateur reste écarté à la demande de l'utilisateur. [Recette produit](PHASE-1.md), [recette POC](POC-WINDOWS.md), [dépendances](DEPENDENCIES.md).

### Environnement réellement observé

- Windows x64, noyau `10.0.26300`, build registre `26300.9974`, DisplayVersion `26H2`. Le champ historique ProductName renvoie `Windows 10 Pro`. La lecture CIM initialement refusée dans le sandbox a ensuite réussi hors sandbox : `Microsoft Windows 11 Professionnel`, version `10.0.26300`, architecture `64 bits`. Aucun réglage système modifié.
- Rust `1.100.1 (20ddd0171 2026-11-25)`, host `x86_64-pc-windows-msvc` ; Cargo `1.100.1 (3acc79c0c 2026-11-05)`. Toolchain exacte dans rust-toolchain.toml ; rustfmt/clippy présents. rustup a automatiquement matérialisé le toolchain nommé `1.100.1`, de même version que `stable` déjà installé. Inno Setup et le POC ont ensuite été installés après deux autorisations explicites distinctes (voir journal ci-dessous) ; aucun SDK ajouté.
- Visual Studio Developer PowerShell `17.14.45`, linker MSVC `14.44.35230.0`, `cl.exe` détecté ; WindowsSDKVersion actif `10.0.28000.0`, includes `10.0.26100.0` et `10.0.28000.0` disponibles ; CMake `3.31.6-msvc6`.
- Accès crates.io initialement refusé dans le sandbox ; `cargo info gpui-kit@0.12.0`, résolution et téléchargement exécutés hors sandbox. Documentation officielle installation 0.12.0 consultée ; signatures vérifiées dans les sources des versions effectivement téléchargées.
- Pilotage GUI externe : le runtime `node_repl` requis par computer-use n'est pas exposé. Le POC vérifie désormais ses propres interactions clavier via l'API native publique GPUI, dans une vraie fenêtre Windows. Aucun clavier/souris système injecté, aucune capture visuelle ou lecture Narrateur effectuée. Distinguer ces événements en processus d'une recette visuelle humaine.

### P0.1 — Workspace et dépendances : VALIDÉ

Workspace virtuel resolver 3, édition 2024, quatre packages `career-*`, binaire `career-tracker`, publication Cargo désactivée. Domaine vide et indépendant ; application expose les ports ; infrastructure contient seulement les adaptateurs POC ; desktop compose le runtime et GPUI. Pas de modèle métier phase 1.

GPUI Kit `=0.12.0`, GPUI `gpui-pre 0.3.15`, composants/base/assets `0.12.0` ; SQLx `0.8.6`, Tokio `1.54.1`, tray-icon `0.21.3`, notify-rust `4.19.0`, windows-sys direct `0.61.2`, winreg `0.56.0`. Cargo.lock généré. `cargo tree -d`, `cargo tree -i gpui-pre` et `cargo tree -i libsqlite3-sys` exécutés : un moteur GPUI, une version SQLite native `0.30.1`. Les autres doublons transitifs sont relevés dans DEPENDENCIES.md. Métadonnées de MSRV/licences inspectées ; les notices de distribution ne sont pas encore produites.

### Commandes de contrôle — campagne historique de phase 0

| Commande depuis la racine | Résultat |
|---|---|
| `cargo fmt --all -- --check` | Réussi sur l'état final |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | Réussi lors de la campagne initiale ; campagne courante bloquée par LNK1104 sur une DLL de macro dans le cache existant |
| `cargo clippy --workspace --all-targets --locked --target-dir target/quality -- -D warnings` | Campagne courante réussie sur les mêmes sources, aucun warning masqué ; cache isolé |
| `cargo test --workspace --locked` | Réussi : 13 tests, 0 échec, 0 ignoré ; doctests sans cas |
| `cargo build --workspace --locked` | Réussi natif Windows MSVC debug |
| `cargo build --workspace --release --locked` | Réussi natif Windows MSVC optimisé |
| `cargo tree --locked -d` et graphes inverses | Exécutés et inspectés |
| `cargo metadata --format-version 1 --locked --offline` | Exécuté, MSRV/licences inspectées |
| `git diff --check` | Exécuté ; aucun défaut signalé sur les fichiers suivis (dépôt initial sans commit) |

Les erreurs intermédiaires ont été corrigées : retour `AsyncApp::update` pris à tort pour un Result, emprunt de focus au moment de créer la fenêtre, deref du test SQLx, collision entre macro `gpui_kit::test` et test Rust avec un import glob, avertissements Clippy et dépendances inutilisées. Aucun warning ou test désactivé pour faire passer les contrôles.

### P0.2 / P0.4 — Fenêtre, runtime, tray, IPC : PARTIEL

Vue POC avec compteur, actions Ctrl+I/Ctrl+Q, boutons clavier GPUI Kit, tâche Tokio succès/erreur et canal oneshot vers le contexte UI. Le runtime Tokio appartient à main ; aucun block_on dans les callbacks. Les deux boutons async sont désactivés pendant l'attente, le compteur reste disponible. Palettes POC centralisées, choix clair/sombre/système, observer d'apparence remplacé à chaque nouvelle fenêtre, tokens synchronisés via Theme::change/update et assets embarqués. Le contenu peut défiler avec Scrollable et un inset intérieur pour préserver le focus. La vue Entity est conservée lorsque la fenêtre est détruite/recréée.

`QuitMode::Explicit` empêche la sortie à la dernière fenêtre fermée. `App::hide()` est un no-op dans le backend Windows 0.3.15 inspecté : Masquer détruit seulement la fenêtre, Afficher recrée la surface en conservant la vue. L'icône et le menu vivent sur le thread GPUI disposant de la boucle Win32. Shutdown notifie les workers, ferme le pool et détruit le tray ; l'attente finale du runtime est bornée.

Instance : mutex nommé par SID dans l'espace Global pour respecter le périmètre par utilisateur ; pipe DACL limitée au SID courant, clients distants refusés, trames limitées aux commandes Show/NewApplication, attente client bornée. Aucun argument n'est exécuté. `--data-dir` est interprété uniquement au démarrage primaire ; un second lancement transmet la commande à cette instance, tous dossiers confondus. L'unsafe est circonscrit aux handles/token/SDDL, commenté et couvert par le test réel mutex/pipe. Les droits depuis un autre compte, les sessions simultanées et la récupération après crash brutal restent des recettes ouvertes. Le choix Global a été vérifié dans la [documentation Microsoft sur les espaces de noms noyau](https://learn.microsoft.com/en-us/windows/win32/termserv/kernel-object-namespaces) : le privilège de création globale concerne les mappings et liens symboliques, pas les mutex.

Tests/smokes exécutés :

- Test automatique `exclusive_recovery_and_validated_ipc` : acquisition primaire/secondaire, transfert NewApplication sur vrai pipe Windows, rejet des octets inconnus, libération/réacquisition après fermeture des handles. Ne simule pas un crash système ni deux comptes.
- `target/debug/career-tracker.exe --data-dir "./poc-data background smoke" --background --smoke-seconds 3` dans le sandbox : ÉCHEC enregistré (code 1 après ajout du contrôle Shell), rectangle tray non confirmé et message fournisseur `Error removing system tray icon`. Le constructeur tray peut réussir en attendant Explorer : son succès seul ne suffit pas.
- Même smoke hors sandbox, dossier `poc-data background interactive smoke` : code 0, `POC tray rectangle confirmed by Windows Shell`, aucun avertissement de suppression, sortie automatique. Ceci prouve l'enregistrement Shell pendant la boucle sans fenêtre ; aucun clic menu n'est validé.
- Premier pilote double processus debug : assertion de fenêtre visible en une seconde ÉCHOUÉE, lancé avec `Start-Process -WindowStyle Hidden`. Le processus a ensuite terminé automatiquement et le rectangle tray a été confirmé ; le test a été corrigé pour la création d'une fenêtre interactive et une attente bornée plus longue.
- Pilote double processus release corrigé, hors sandbox, `--background --smoke-seconds 10` puis `--new-application` : handle principal initial 0, handle après IPC non nul, second processus code 0, primaire code 0, rectangle Shell confirmé, stderr vide ; aucun processus POC restant après sortie. Le contrôle automatisé équivalent est conservé dans `poc/Smoke-Windows.ps1`. Il prouve la création de fenêtre, sans lecture des pixels ni interaction humaine.
- `poc/Smoke-Windows.ps1` exécuté hors sandbox : PASS (primaire code 0, tray confirmé, stderr vide). Les traces synthétiques restent dans target, exclu de Git.

Campagne complémentaire exécutée : `poc/Verify-UI.ps1` PASS sur vraie fenêtre release (événements appui ET relâchement). Ctrl+I, Tab/Espace/Entrée, compteur actif pendant Tokio, refus de réactivation pendant l'attente, retour succès/erreur, trois choix de thème, dix cycles fermeture/recréation avec état et focus conservés, redimensionnement à 540×560 et rectangle tray confirmé. Un premier pilote avait oublié KeyUp : son assertion Tab/Espace a échoué ; correction du pilote selon la source GPUI, puis réexécution réussie. Aucun défaut clavier produit n'est déduit de cet échec de pilote.

`poc/Smoke-Windows.ps1 -CrashFirst` PASS : arrêt forcé du seul PID synthétique après confirmation de son IPC, ligne SQLite identique à la réouverture, nouvelle instance primaire sur le même dossier puis double lancement, fenêtre créée et arrêt propre code 0 sans stderr. Traces sous `target/smoke ca92b6adce46403ca200eb5d47703ddc`. Les tests Rust couvrent maintenant aussi une vraie trame IPC invalide, un client silencieux expulsé après deux secondes et une commande Show valide ensuite. `receive` attend un octet complet plutôt que de traiter un réveil de readiness comme une lecture garantie.

Retour humain complémentaire : « le clavier (macro + navigation) fonctionne, le theme aussi, le tray aussi ». Raccourcis/navigation, thème et fonctionnement courant du tray sont confirmés humainement. Ce retour ne détaille pas les variantes système, chaque commande du menu, les dix cycles, Explorer ou l'arrêt de session ; ne pas lui attribuer ces scénarios spécifiques.

Tokio succès/erreur, incrémentation pendant l'attente et redimensionnement sont ensuite confirmés humainement. L'utilisateur ne souhaite pas tester Narrateur : test non exécuté, écarté explicitement à sa demande ; aucune conformité lecteur d'écran revendiquée et aucune attente de ce test pour la gate de cette campagne.

Restent à préciser ou tester : DPI réels (125/150 % requis par P0.2 ; 100/200 % et multi-écran selon matériel), suivi du thème système si non testé, récupération du tray après redémarrage Explorer, Quitter/Ctrl+Q si non testés et arrêt de session avec le POC actif. Le redimensionnement confirmé ne prouve pas les échelles DPI Windows. P0.2/P0.4 restent ouverts.

### P0.3 — SQLite : VALIDÉ

Migration embarquée `0001_poc.sql` : probe, contrainte enfant FK et rappel POC. Requêtes paramétrées. Fichiers temporaires dont chemin avec espaces ; pool limité à deux connexions, FK activées pour chaque connexion, WAL et busy_timeout 500 ms contrôlés sur deux connexions simultanément acquises.

Tests exécutés : CRUD positif, PK dupliquée et valeur vide refusées, FK invalide refusée, rollback explicite, contention d'écriture (échec après délai réellement attendu >=400 ms), migration/réouverture et valeur conservée, parent de DB inexistant refusé. `--self-check --data-dir "./poc-data with spaces"` exécuté deux fois : même ligne synthétique lue dans deux processus successifs. Aucun serveur ni DB réelle utilisée.

### P0.5 — Notification et rappel : PARTIEL

Port NotificationService et adaptateur notify-rust avec AppUserModelID explicite `CareerTracker.Phase0` ; aucun fallback vers l'identité PowerShell. Rappel unique persistant à +10 s par dossier avec `--reminder`, polling Tokio une seconde, rattrapage à la réouverture et après reprise du runtime. Trois tentatives au maximum par processus avec délai de trente secondes en cas d'erreur ; ligne conservée et affichée indépendamment de l'état de livraison. Un succès API est affiché comme « accepté par Windows », pas comme preuve d'une bannière visible.

Test automatique exécuté : frontière d'échéance, fermeture/réouverture, reprogrammation ignorée sans reporter la date, marquage de livraison, absence de nouveau rappel logique et conservation de son historique. Pas de lease concurrente ni garantie exactly-once ; crash émission/persistance peut répéter le toast. Le scheduler métier complet reste hors phase 0.

`poc/phase0.iss` a été compilé avec Inno Setup 6.7.4 puis installé par utilisateur après autorisation. Le raccourci Démarrer a été inspecté via la propriété Shell `System.AppUserModel.ID` : valeur exacte `CareerTracker.Phase0`. Aucun autostart implicite à l'installation.

Un vrai test du POC installé a été exécuté, lui aussi autorisé : `--background --reminder --smoke-seconds 18 --data-dir "<dossier isolé>"`. Processus terminé avec code 0, rectangle tray confirmé, stderr vide ; `--self-check` lit ensuite une ligne rappel conservée avec livraison acceptée par Windows (`Some((1796556644, true))`).

Rattrapage installé exécuté : premier processus `--background --reminder --smoke-seconds 3`, lecture de la ligne `Some((1796556739, false))`, attente de dix secondes après sortie, deuxième processus `--background --smoke-seconds 5` sur le même dossier sans reprogrammer. Même échéance conservée et livraison devenue `true`, deux sorties code 0 sans stderr. Traces : `target/catchup-probe 16924da788ad40b88b2602b5d748fb5c`.

**L'acceptation WinRT réelle, le rattrapage après arrêt et la réception humaine du toast sont établis.** Le 2026-12-06, l'utilisateur confirme : « j'ai bien eu un toast ». Cette déclaration valide la réception visuelle du toast de la campagne ; elle ne précise ni le libellé exact de l'identité affichée ni lequel des deux scénarios a été observé. L'AUMID propre au POC est vérifié techniquement sur le raccourci et dans l'adaptateur. Aucun test de veille ni changement du mode Ne pas déranger exécuté ; P0.5 reste partiel. Une tentative de lecture de l'historique limité au seul AUMID POC via PowerShell a échoué car le type WinRT ToastNotificationManager n'y est pas exposé ; aucun accès à l'historique des autres applications. Actions riches/clic d'activation non implémentés, report non bloquant autorisé par le protocole MVP.

### P0.6 — Autostart : VALIDÉ

Port AutoStartService, simulation en mémoire et adaptateur Windows limité à `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, valeur `CareerTracker`. CLI dédiée statut/enable/disable ; enable/disable refusent une valeur existante pointant vers un autre exécutable. Aucun HKLM ni élévation requis. Commande `"<exe>" --background`, chemin absolu .exe, rejets des guillemets/contrôles et chemins relatifs.

Tests sur simulation : lecture vide, activation, chemin avec espaces correctement quoté, entrée invalide ne modifiant pas l'état, désactivation idempotente. `--autostart-preview` exécuté : commande correcte vers le binaire debug, sans lecture/écriture du registre. `--unknown` exécuté : refus avec code 1.

**Aller-retour sur le registre réel exécuté et réussi après autorisation « faisons l'autostart » le 2026-12-06.** `poc/Verify-Autostart.ps1` utilise l'exécutable POC installé et refuse toute valeur `CareerTracker` préexistante. État initial : absente et statut CLI None. Activation : code 0, type REG_SZ vérifié par lecture .NET indépendante, contenu exact `"%LOCALAPPDATA%\CareerTrackerPhase0\career-tracker.exe" --background` (variable développée en chemin absolu dans le registre), statut CLI Some. Désactivation dans finally : code 0, valeur absente à nouveau, statut CLI final None. Seule la valeur `CareerTracker` a été manipulée. Traces : `target/autostart-probe 61d1fc18b2ff4feabdc848d90707e5c8`.

Premier pilote non concluant : lecture et contrôle de nettoyage réalisés sans attendre explicitement la fin des commandes GUI ; assertion « valeur encore présente » en échec. La lecture ultérieure a trouvé la valeur déjà absente ; un disable explicitement attendu a retourné 0 et confirmé son absence. Le pilote reproductible attend maintenant chaque processus avec Start-Process -Wait -PassThru, contrôle ExitCode/stderr, puis lit le registre. Aucun changement de code Rust nécessaire ; les commandes runtime réelles et le nettoyage sont validés par la réexécution réussie.

**Lancement à l'ouverture de session confirmé par l'utilisateur : « il s'est lancé ».** Ce retour fait suite à la recette d'activation puis déconnexion/reconnexion fournie. Lecture après ce retour : valeur Run CareerTracker présente et correspondant exactement au POC installé avec --background. Le lancement est une preuve humaine, distincte des contrôles de configuration automatisés ; le retour ne détaille pas l'apparence de la fenêtre ou de la console.

Nettoyage de cette recette exécuté ensuite dans le périmètre d'autostart déjà autorisé : --autostart-disable attendu, code 0, valeur Run absente, --autostart-status attendu, code 0 et sortie None, stderr vide. Traces : `target/autostart-session b86f44889ef74b168f2d4418326f260b`. Aucun processus utilisateur arrêté et aucune session Windows fermée par l'agent.

**Contrôle humain négatif confirmé ensuite : « il ne s'est pas démarré ».** Ce retour fait suite à la demande de déconnexion/reconnexion sans réactivation de l'autostart. Lancement avec activation, désactivation effective, nettoyage et absence de lancement à la connexion suivante sont ainsi couverts par les preuves automatisées et les deux retours humains distincts. P0.6 est validé pour le POC installé ; la recette devra être refaite sur le produit à T5.4. Ce résultat ne valide pas les autres gates, les DPI ni le cycle de vie complet du tray.

**État conservé : autostart désactivé, valeur CareerTracker supprimée lors du nettoyage vérifié.** Aucun changement de registre supplémentaire réalisé pour consigner ce retour. La désinstallation reste distincte.

### P0.7 — Gate : BLOQUÉE PAR RECETTES RESTANTES

Workflow `.github/workflows/windows.yml` préparé : toolchain exacte, fmt/clippy/tests/debug/release, checkout épinglé, aucun secret requis. CI distante non exécutée ; aucun push ni commit effectué. P0.1/P0.3/P0.6 cochés ; les autres cases restent ouvertes. Continuer la recette humaine de phase 0, sans implémenter la phase 1. Pas d'élément établissant un échec durable de Rust/GPUI justifiant un changement de stack.

## Journal complémentaire — références graphiques et validations indépendantes (2026-12-06)

- Les neuf documents demandés ont été relus et le XML complet des treize SVG parsé. Analyse : `docs/design/IMPLEMENTATION_NOTES.md`. Règles intégrées à AGENTS.md ; aucune maquette originale modifiée, aucune page métier commencée avant gate.
- Palette : fonte Segoe UI 14, rayon 6 et couleurs du design system centralisés dans `desktop/src/poc/theme.rs`. L'accent sombre blanc/#4879D7 ne donne que 4,21:1 : adaptation documentée vers #3F6CC4 (5,06:1), contre 6,00:1 pour le clair #315FBD. Deux tests vérifient les paires de texte/focus et la résolution du choix système ; pas de revendication sur tout composant ou les pixels.
- Scheduler : extrait de la composition desktop vers `infrastructure::poc_scheduler`, avec NotificationService injectable et tick en UTC explicite. Trois nouveaux tests exécutés : échéance/rattrapage/déduplication après réouverture, retry à 30 s limité à trois tentatives avec rappel conservé et arrêt prompt/SQLite fermé, erreur DB sans appel de notifier ni faux succès. Les notifications de ces tests sont des substituts, pas des toasts Windows. L'UI distingue désormais les tentatives épuisées d'une erreur DB et d'une horloge indisponible.
- Test-support : essai `cargo test -p career-desktop --no-run --offline` refusé faute de criterion en cache. Essai connecté ensuite refusé sur `rand_xorshift ^0.5`, requis par `proptest 1.12.0` dans la branche optionnelle gpui-fast/test-support de GPUI Kit 0.12.0. Dépendance de développement retirée : aucun fork, aucune seconde version GPUI, aucun changement du lockfile applicatif. Les tests natifs utilisent les API publiques réelles de la version verrouillée ; aucune prétention de test headless Kit réussi.
- Clippy : deux exécutions normales ont échoué sur LNK1104, DLL sqlx-macros du cache existant inaccessible. La cause exacte du détenteur du fichier n'est pas établie ; aucun processus utilisateur arrêté, aucun cache supprimé. Tous les contrôles Clippy ont ensuite réussi dans `target/quality`, sans désactivation de règle.
- Autorisation explicite 1 reçue : installation d'Inno Setup 6 uniquement. Version 6.7.4 téléchargée depuis la [publication officielle](https://github.com/jrsoftware/issrc/releases/tag/is-6_7_4), Authenticode Valid, éditeur Pyrsys B.V. vérifié selon les [instructions officielles](https://jrsoftware.org/inno-setup/downloads/verify). SHA-256 de l'installateur outil : `A549929319F9120716677C685535CA4671E4B937B5FDC87E2585F32D8EB30E8C`. Installation `/CURRENTUSER /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP-` dans `%LOCALAPPDATA%\Programs\Inno Setup 6`, code 0. Aucun SDK ajouté, pas de modification de la stack.
- ISCC 6.7.4 a compilé `poc/phase0.iss` sans erreur vers `target/poc-installer/CareerTrackerPhase0-Setup.exe`. Une seconde compilation a intégré la sortie diagnostique du rappel ajoutée à --self-check. Le POC reste non signé et non publié ; compilé ne signifie pas recette installation/désinstallation complète.
- SHA-256 du dernier installateur POC compilé : `17A1C8450E199562BBE3561D2E7C6910D5CDD2C0A8CF377D808450010E3AF57E`. Empreinte calculée via SHA256 .NET (Get-FileHash non exposé dans le shell restreint) ; ce hash identifie l'artefact local, pas une signature de code.
- Autorisation explicite 2 reçue : installation du POC et test de toast, sans autostart ni déconnexion. Installation `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP-`, code 0, dossier `%LOCALAPPDATA%\CareerTrackerPhase0` auparavant absent. Raccourci avec identité propre contrôlé. La commande d'autostart quotée a seulement été prévisualisée vers cet exécutable installé.
- Retour humain reçu : réception du toast confirmée. Mise à jour documentaire uniquement ; aucun test Rust relancé et aucune autorisation d'autostart déduite de ce retour. Les résultats des contrôles du code restent ceux consignés ci-dessus.
- Autorisation explicite 3 reçue ensuite : « faisons l'autostart ». Aller-retour réel activation/lecture/désactivation exécuté avec le POC installé, puis statut None et absence de la valeur confirmés. Script dédié ajouté ; les recettes humaines de session restent à faire. Les contrôles Rust n'ont pas été relancés pour ces changements de pilotes et de documentation ; aucun source Rust ou binaire modifié.
- Le même défaut d'attente a été éliminé des commandes secondaires de `poc/Smoke-Windows.ps1` : leurs codes de sortie sont désormais lus sur les processus explicitement attendus, sans dépendre d'un LASTEXITCODE antérieur. Réexécution `-CrashFirst` réussie : probes SQLite, IPC avant/après crash et sortie primaire 0, sans stderr. Traces : `target/smoke 4faf7e326c594809bc297b0fabcb6e6c`.
- Retour humain de session reçu ensuite : lancement automatique confirmé. La valeur Run pointant vers le POC a été vérifiée puis supprimée avec sa CLI ; statut final None et nettoyage confirmés. Attente du contrôle humain négatif à la connexion suivante. Aucun code modifié ni test Rust relancé pour cette consignation et ces commandes runtime.
- Retour humain de session négatif reçu ensuite : absence de lancement après désactivation confirmée. Recette P0.6 clôturée, ROADMAP et README actualisés. Aucune modification du code, réactivation de l'autostart ou nouvelle exécution des tests Rust pour cette mise à jour documentaire.
- Les traces d'outils et données synthétiques sont sous target, exclu de Git. Aucun commit ni push. Les références SVG restent des données de conception, jamais une UI finale.

## Campagne assistée complémentaire — 2026-12-06

- Ajout du délai POC `--reminder-delay-seconds` (10 à 3600 secondes, seulement avec `--reminder`) pour préparer humainement la mise en veille. Défaut inchangé à dix secondes ; échéance UTC vérifiée contre le dépassement. Test positif/négatif des arguments exécuté.
- `poc/Start-ManualValidation.ps1` prépare des dossiers synthétiques distincts pour fenêtre, veille et bannière masquée, avec PID et journal de session ; sa syntaxe PowerShell a été vérifiée. Aucune mise en veille, modification de DPI, thème système, Ne pas déranger ou registre effectuée par ce pilote. Recette détaillée A–D dans POC-WINDOWS.md ; rédaction et lancement ne valent pas validation humaine.
- Première tentative de Clippy dans le shell ordinaire : échec LNK1104 sur `msvcrt.lib`, avec linker VS18 sélectionné sans environnement de bibliothèques correspondant. Relance dans Developer PowerShell VS2022 existant, linker `14.44.35207` : fmt, Clippy dans `target/quality`, 13 tests, build debug et release tous réussis (code final 0). Aucun SDK installé et aucun cache supprimé.
- Installateur recompilé avec Inno Setup 6.7.4 et POC installé mis à jour dans le périmètre déjà autorisé, code installation 0. SHA-256 du nouvel installateur : `C699F63F19BFB90D2328E71F94D1FB11B2F6F768E0ED565AD7D818133556219D` ; l'empreinte `17A1…` du journal précédent identifie la campagne antérieure.
- Nouvelle exécution de `poc/Verify-UI.ps1` : PASS, code 0, stderr vide ; clavier natif, Tokio succès/erreur, trois thèmes, dix cycles et tray. Traces : `target/ui-probe cad757e4bd43434791b5c151d5c668d4`. Cette preuve reste distincte d'une observation visuelle, Narrateur et DPI réels.
- Nouvelle exécution de `poc/Smoke-Windows.ps1 -CrashFirst` : PASS, processus primaire code 0, tray confirmé et stderr vide ; donnée SQLite conservée après arrêt brutal synthétique et IPC disponible à la reprise. Traces : `target/smoke c7e81156848f45f1bb0f0938dd63ad15`.
- Scénario manuel Window lancé avec succès, PID `15084`, dossier `target/manual-window 51778be879904997b1c42c6beb014c74`. Retour humain clavier/Tokio/Narrateur demandé, pas encore reçu ; aucun succès humain supplémentaire acquis. Le processus reste à disposition de l'utilisateur.
- Retour reçu ensuite : clavier (raccourcis et navigation), thème et tray fonctionnels selon l'utilisateur. Ces observations sont consignées comme preuves humaines ; Tokio, Narrateur, DPI, Explorer, veille et Ne pas déranger ne sont pas déclarés testés par ce retour. Mise à jour documentaire seulement, aucun test Rust relancé.
- Retour suivant : « tokio, les erreurs et l'incrémentation pendant fonctionnent aussi », redimensionnement fonctionnel. Essais correspondants validés humainement. L'utilisateur ne souhaite pas tester Narrateur : non exécuté et écarté sur instruction explicite, sans prétention de réussite ou de conformité d'accessibilité. DPI réels non précisés. Aucun code modifié ni test Rust relancé pour cette consignation.
- Aucun remote Git configuré : CI hébergée non exécutée, aucun push. Les cases bloquantes restent ouvertes et la phase 1 n'est pas commencée.

## Dernier retour humain — clôture des recettes locales

L'utilisateur confirme : « le cycle de vie fonctionne, le DPI aussi, les notifications aussi », en réponse à la liste restante (DPI, cycle de vie, reprise après veille/identité/Ne pas déranger). Cette déclaration est retenue comme validation humaine globale de ces catégories, avec les preuves automatiques déjà établies ; P0.2/P0.4/P0.5 sont clôturés. Aucun relevé précis d'échelle, libellé de toast, horaire de veille ou journal détaillé d'Explorer/session n'est fourni : ne pas en inventer et ne pas présenter ces observations comme des tests exécutés par l'agent. L'identité technique du raccourci et de l'adaptateur reste vérifiée séparément. Narrateur reste non testé et écarté à la demande de l'utilisateur.

Les statuts partiels et attentes des sections précédentes décrivent la chronologie avant ce retour ; cet état courant les remplace. La CI hébergée reste non exécutée : aucun remote Git configuré. Le workflow prévoit fmt, Clippy, tests, builds debug/release sur un runner Windows avec le toolchain épinglé. Aucun code modifié, aucun test Rust relancé, aucun commit ni push pour cette consignation. La gate P0.7 reste ouverte et la phase 1 n'est pas commencée.

## Premier push et première CI — 2026-12-06

Push explicitement autorisé. Le remote configuré est `Kotsudes/career-tracket` (orthographe du dépôt conservée), branche main, initialement vide. 53 fichiers inclus : sources, manifests, Cargo.lock, documentation, treize SVG synthétiques, scripts POC, licence et workflow. Les skills installés et leurs jonctions locales sont exclus ; skills-lock.json conserve leur provenance épinglée. Les données, binaires et logs restent exclus sous target.

Premier commit local SHA-1 `ed1072675030e78d806cfcbfe9dfced2c26c419b` : push refusé par le protocole distant annonçant object-format=sha256. Diagnostic initial inversé, corrigé après lecture des capacités réelles. Export/import Git vers une copie SHA-256 isolée, vérification des contenus committés des 53 fichiers via hash-object, sans confondre les fins de ligne des checkouts Windows. Push du commit converti `10a251cc976d8b65da1a5209e265b454b5e6d70e7284260baa6ff14804979515` réussi. Git local aligné sur SHA-256, main suit origin/main ; état propre confirmé après rafraîchissement de l'index. Le déplacement initial a conservé le contenu original mais échoué sur le dossier masqué vide ; celui-ci a ensuite reçu une copie du Git converti vérifié. Sauvegarde SHA-1 complète conservée sous `target/git-conversion-a7a4b6b90def4fc69ea31d7d509c772a/original-sha1.git`.

[Première CI Windows](https://github.com/Kotsudes/career-tracket/actions/runs/47650308898) réellement exécutée : échec du checkout avec Git 2.56.1, initialisation SHA-1 et fetch refusant le commit SHA-256. Toolchain, fmt, Clippy, tests et builds distants tous **skipped**, donc non validés. Correction minimale : `GIT_DEFAULT_HASH=sha256` sur le checkout officiel épinglé, afin d'initialiser le format attendu. Réexécution nécessaire ; aucune réussite distante anticipée, aucune phase 1 commencée.

## CI Windows réussie et clôture de phase 0 — 2026-12-06

La seconde exécution distante [47650581150](https://github.com/Kotsudes/career-tracket/actions/runs/47650581150), job `146085455539`, s'est terminée avec conclusion **success**, après correction du format Git du checkout. Toutes les étapes sont success, aucune étape de contrôle ignorée : checkout, installation Rust 1.100.1, fmt, Clippy avec `-D warnings`, tests, build debug et build release, avec --locked lorsque applicable. Logs inspectés : 4 tests desktop et 9 infrastructure réussis, soit **13 réussis, 0 échec, 0 ignoré** ; doctests sans cas. Runner Windows Server 2025 Datacenter, image `windows-2025-vs2026`, runner 2.338.2. Début 13:40:22 et fin 13:58:11 heure de Paris (12:40:22–12:58:11 UTC).

Ce résultat valide les contrôles automatiques sur un environnement Windows distant propre. Les essais graphiques et de session restent les preuves humaines déjà consignées sur Windows 11 ; aucun essai GUI distant n'est revendiqué. La phase 0 est clôturée avec l'exception Narrateur explicitement demandée et les actions riches toast reportées conformément au MVP. Les statuts ouverts des journaux précédents sont historiques et remplacés par cet état courant. La phase 1 n'a pas été commencée.

Cette clôture modifie seulement la documentation ; les sources et le workflow restent ceux du commit testé `ab2345a…`. Aucun contrôle Rust local supplémentaire nécessaire pour cette consignation. Le commit documentaire utilise `[skip ci]` pour éviter une nouvelle compilation des mêmes sources ; il ne constitue pas une nouvelle preuve de test. `git diff --check` exécuté et réussi avant l'envoi autorisé.

## Licence du projet — 2026-12-06

À la demande de l'utilisateur, ajout du texte MIT standard dans LICENSE, copyright 2026 Kotsudes (nom configuré dans Git), mention dans README et `license = "MIT"` hérité par les quatre packages Cargo. Les licences tierces restent distinctes. `cargo metadata --no-deps --format-version 1 --locked --offline` confirme MIT pour les quatre packages ; `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked --target-dir target/quality -- -D warnings`, `cargo test --workspace --locked` (13 tests réussis, aucun échec/ignoré), `cargo build --workspace --locked` et `git diff --check` réussis, code final 0. Reconstruction des dépendances effectuée sans arrêt de processus utilisateur ni suppression de cache. Aucun commit ni push, aucun changement de gate ou début de phase 1.

## Phase 1 — fondations et shell (2026-12-06)

- Reprise depuis un dépôt propre, phase 0 clôturée ; première tâche admissible T1.1, puis T1.2/T1.3, enfin shell T1.4 et préparation CI indépendante T1.5. Consignes, docs et skills GPUI Kit lus ; XML des treize SVG analysé. Aucun exemple fictif importé.
- T1.1 : graphe `application -> domain`, `infrastructure -> application/domain`, composition desktop. Binaire produit `career-tracker` séparé de `career-tracker-poc`, migrations/bases et marqueurs distincts, refus mutuel y compris dans les sous-dossiers marqués. Résolution LocalAppData via API Windows ; aucun dossier produit réel initialisé par les contrôles. `Verify-Storage.ps1 -TargetDir target/quality` PASS : deux réouvertures de chaque base et refus croisés code 1, hashes des bases inchangés. Traces `target/storage-probe 37ad8ffc214449c487422ade2fbe2e0a`.
- T1.2 : quinze tables MVP, dix catégories, huit règles et préférences, migrations embarquées avec build.rs. Tests DB vide/v1 vers v2/réouverture, seeds sans écrasement, FK/WAL/timeout sur quatre connexions et contention réelle, dates/instants/UUID/JSON, références CV et versions immuables, contact N:M et conservation de l'historique, appartenance entretien/rappel et clé de déduplication. Pas de scheduler métier ni de CV réel importé.
- T1.3 : valeurs métier, ports, DTO et erreurs typés ; création candidature/historique atomique, rollback prouvé par erreur d'historique injectée ; horloge fixe dans les tests des services. URL HTTP(S) sans identifiants, noms normalisés explicitement, date requise pour un état envoyé ; retrait d'une offre non envoyée permis. Les opérations métier complètes restent aux phases suivantes.
- T1.4 : neuf destinations, Sidebar et boutons Kit accessibles au clavier, thème clair/sombre/système enregistré via Tokio/SQLite, formulaire d'apparence, composant d'état vide, tableau vide borné, chargement/erreur/réessai. Conteneur racine Kit, décoration native, tokens partagés et métriques centralisées. Vues métier non peuplées à ce stade ; recherche désactivée. Écarts et recette humaine détaillés dans PHASE-1.md. `Verify-Shell.ps1 -TargetDir target/quality` PASS : événements Tab/Entrée et Ctrl+Tab, F5, persistance du thème, resize 900×600 ; deuxième processus sur dossier invalide, erreur et réessai. Traces `target/shell-probe d700875df3844992b60cca276d52d6b5`. Aucun pixel, DPI réel ou observation humaine du shell revendiqué.
- Non-régression POC debug : `Verify-UI.ps1 -TargetDir target/quality -Configuration debug` PASS, traces `target/ui-probe ac053b7c020b4c7dab19d7a558a93739` ; `Smoke-Windows.ps1 -TargetDir target/quality -Configuration debug -CrashFirst` PASS, traces `target/smoke 8f1a8a9da10649df921dc255872a8fa8`. Aucun autostart, toast réel ou installateur exécuté dans cette campagne.
- Contrôles de l'état final dans Developer PowerShell VS2022 existant, `CARGO_TARGET_DIR=target/quality` : `cargo.exe fmt --all`, `cargo.exe fmt --all -- --check`, `cargo.exe check --workspace --locked`, `cargo.exe clippy --workspace --all-targets --locked -- -D warnings`, `cargo.exe test --workspace --locked`, `cargo.exe build --workspace --locked` réussis. **30 tests, 0 échec, 0 ignoré** : 3 domaine, 19 infrastructure, 4 produit et 4 POC ; deux tests de palette partagée sont compilés dans chacun des deux binaires. Architecture Cargo et syntaxe des scripts PowerShell contrôlées. `git diff --check` réussi. Aucune nouvelle version transitive : seuls les liens directs du workspace changent dans Cargo.lock.
- Corrections utiles : premier test de migration utilisait à tort Default pour Migrator ; remplacé par l'API publique Migrator::new sur la migration v1 isolée. Corrections d'imports/signatures GPUI et d'un emprunt de focus, puis warning Clippy corrigé sans allow. Le profil PowerShell enveloppe `cargo` dans une fonction qui perd `--` : utiliser `Initialize-MSVC` puis `cargo.exe` pour les contrôles. Aucun processus utilisateur arrêté ni cache supprimé.
- Nouvelle stratégie demandée ensuite par l'utilisateur intégrée à AGENTS.md/Definition of Done : check/fmt par tâche, tests métier ciblés, UI manuelle, Clippy/suite globale en fin de phase, release aux livraisons. Tests existants conservés, aucune cible de couverture. Après cette consigne, seuls check/fmt relancés (réussis). CI : cache actions/cache v5 épinglé à `caa296126883cff596d87d8935842f9db880ef25`, check/fmt ordinaires, options explicites phase_checks/delivery_build ; configuration distante pas encore exécutée.
- Retour humain T1.4 reçu : navigation entre les neuf rubriques, clavier/focus, thèmes/F5, redimensionnement/DPI et comparaison des références confirmés, avec une seule anomalie : navigation centrée au lieu d'être alignée à gauche. Correction : contenu de Button dans une ligne pleine largeur alignée à gauche ; icônes seules centrées en mode compact. Le bouton Kit conserve clavier, sélection et focus. Check/fmt réussis ; aucune suite globale ou nouveau test GUI automatique pour cette correction visuelle. Réouverture debug préparée après fermeture de la fenêtre confirmée par l'utilisateur ; confirmation ciblée de l'alignement encore attendue.
- Les migrations SQL sont forcées en LF par .gitattributes pour stabiliser leurs checksums entre Windows et CI. Après nettoyage de deux lignes vides finales avant premier commit, seuls check/fmt et `cargo.exe test -p career-infrastructure database::tests --locked` exécutés : **7 réussis**, aucun échec/ignoré, 12 tests hors filtre. Les données de revue sont isolées ; aucune base réelle migrée ou supprimée.
- Alignement gauche de la navigation confirmé humainement ensuite. Second retour : état vide de Candidatures à centrer. Correction limitée au composant EmptyState pleine largeur/texte centré et à sa cellule de tableau centrée ; check/fmt réussis, build debug de revue, aucune nouvelle suite de tests. Confirmation visuelle de ce seul point attendue.
- Retour final « Centrage correct » : T1.4 validée humainement après les deux corrections, sans attribuer ce résultat aux pilotes automatiques. T1.5 reste à vérifier sur la configuration CI actualisée avant clôture des fondations. Phase 2 non commencée. Narrateur reste explicitement écarté. Les journaux de phase 0 ci-dessus sont historiques ; les statuts actuels figurent en tête de ce document.

## Historique initial fourni

Date initiale : 2026-12-06. Recherche documentaire effectuée ; environnement de génération Linux, pas de session Windows graphique. Aucun code Rust applicatif, build ni test POC exécuté. Les versions autres que GPUI Kit 0.12 restent à résoudre, verrouiller et tester. Les preuves documentaires sont dans PHASE-0.md.

| Élément | Statut initial | Preuve attendue |
|---|---|---|
| GPUI Kit Windows | Documenté | Build et fenêtre réelle |
| SQLx SQLite | Documenté | Tests CRUD et migration |
| Tokio + GPUI | À intégrer | Tâche async non bloquante |
| tray-icon + GPUI | À intégrer | Checklist GUI et cycle de vie |
| Notifications | Documenté, intégration non testée | Toast identité propre |
| Autostart HKCU | Documenté, non testé | Session réelle autorisée |
| Instance unique | Conception seulement | Deux lancements et IPC |
| Gate P0 | NON VALIDÉ | Toutes preuves bloquantes |

## Journal agent (à compléter à chaque tâche)

### Tâche : identifiant
- Date / OS / version Rust / SDK :
- Versions des dépendances :
- Changements et décisions :
- Commandes exécutées et résultat réel :
- Tests automatiques :
- Tests manuels :
- Bloqueurs / limites :
- Statut : non commencé / en cours / bloqué / validé
- Prochaine tâche :

## Décisions initiales à confirmer par les preuves
Rust + GPUI Kit plutôt que C# ; SQLite/SQLx ; fichiers CV immuables ; stockage local ; autostart opt-in ; scheduler interne ; toast simple MVP ; installateur Inno Setup ; pas d'envoi automatique. Ces choix sont des propositions de conception, pas des exigences explicitement formulées pour chaque bibliothèque. Toute modification significative doit être documentée.
