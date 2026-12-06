# Career Tracker

Application desktop locale de suivi de candidatures. Cible initiale : Windows 11 x64, Rust natif, sans WebView ni serveur. Nom provisoire : Career Tracker.

## Démarrage (PowerShell natif, pas WSL)

Installer Git, Rust via rustup, Visual Studio Build Tools avec Desktop development with C++, MSVC x64 et Windows SDK. Ouvrir Developer PowerShell for VS si le linker n'est pas détecté. Node.js/npm est facultatif pour installer les skills.

```powershell
rustup update stable
rustup default stable-x86_64-pc-windows-msvc
rustup component add rustfmt clippy
rustc -Vv
cargo -V
Get-Command link.exe -ErrorAction SilentlyContinue
mkdir career-tracker
Set-Location career-tracker
git init
```

Copier `AGENTS.md` et `docs/` du kit à la racine de ce nouveau dépôt. Ne pas exécuter `cargo init` si l'agent doit créer le workspace suivant les instructions de la phase 0. Facultativement :

```powershell
npx skills add longbridge/gpui-kit
```

Sélectionner les skills `gpui-kit` et `gpui-kit-design-guides` et l'agent souhaité. Vérifier la source et la compatibilité des skills avec la version verrouillée du SDK.

Ouvrir ensuite le dossier dans VS Code/Codex et transmettre :

> Lis AGENTS.md, docs/SPECIFICATION.md, docs/PHASE-0.md et docs/ROADMAP.md. Commence par la phase 0. Implémente les POC, exécute les contrôles réellement accessibles, documente les résultats dans docs/VALIDATION.md. Ne passe pas à la phase 1 tant que les critères bloquants ne sont pas validés. Si une validation graphique exige une intervention humaine, fournis les commandes et une checklist exacte. Ne déclare jamais un test non exécuté comme réussi.

Après validation de phase 0 :

> Reprends la première tâche non terminée de docs/ROADMAP.md, en respectant AGENTS.md. Implémente-la, teste-la, mets à jour la documentation et poursuis les tâches indépendantes jusqu'au prochain blocage réel.

## Documents

- `AGENTS.md` : règles permanentes de développement.
- `docs/SPECIFICATION.md` : fonctionnalités, architecture, données et UX.
- `docs/PHASE-0.md` : compatibilité documentée et protocole reproductible Windows.
- `docs/PHASE-1.md` : architecture des fondations, stockage isolé et recette du shell produit.
- `docs/ROADMAP.md` : backlog ordonné et critères d'acceptation.
- `docs/VALIDATION.md` : registre initial des preuves et décisions.
- `docs/design/` : design system et treize maquettes SVG officielles ; [analyse et correspondance avec la roadmap](docs/design/IMPLEMENTATION_NOTES.md).

Les phases 0 et 1 sont validées : contrôles locaux, retours humains et CI Windows distante. La phase 2 développe les candidatures ; catalogue et formulaire sont validés ; recherche, filtres et fiche détaillée suivent. Narrateur reste écarté à la demande de l'utilisateur. Voir [VALIDATION.md](docs/VALIDATION.md) pour les preuves et limites, et [PHASE-1.md](docs/PHASE-1.md) pour la recette du shell.

## Exécuter le produit en développement

```powershell
cargo.exe build --workspace --locked
cargo.exe run -p career-desktop --bin career-tracker --locked -- --data-dir "./target/produit-local"
```

Sans `--data-dir`, le produit utilise le dossier connu LocalAppData puis `CareerTracker`. La racine contient `data/career-tracker.sqlite`, les CV et les autres sous-dossiers décrits dans la spécification. Le POC et le produit refusent mutuellement leurs dossiers, y compris les sous-dossiers marqués. Le produit propose la navigation et le thème persistant, les entreprises/catégories dans Paramètres > Données, ainsi que la création/modification/suppression des candidatures. Ctrl+N ouvre le formulaire, Ctrl+S enregistre, F5 actualise. Recherche avancée, fiche détaillée et choix du CV restent aux tâches suivantes. Pour l'instant X et Ctrl+Q quittent le produit, avec confirmation en cas de saisie non enregistrée ; l'intégration tray du produit appartient à T5.4. Le POC conserve son comportement déjà validé.

## Exécuter les POC

Depuis la racine dans PowerShell Windows, avec les prérequis ci-dessus déjà installés :

```powershell
cargo build --workspace --locked
cargo.exe run -p career-desktop --bin career-tracker-poc --locked -- --data-dir "./poc-data avec espaces"
```

Le compteur, les tâches Tokio (succès/erreur), le thème et le menu tray sont des outils de validation, pas des fonctionnalités métier. Fermer la fenêtre conserve le processus ; choisir **Quitter** dans le menu tray ou **Ctrl+Q** dans la fenêtre. `--background` démarre sans fenêtre. Un deuxième lancement demande l'affichage à l'instance active ; `--new-application` transmet une commande POC sans créer de candidature.

Les boutons Clair/Sombre/Système sélectionnent une palette centralisée issue du design system. Le choix système est réévalué lors des changements d'apparence et de la recréation de fenêtre. La surface POC défile verticalement si nécessaire ; elle n'est pas le shell produit et ne charge aucune donnée fictive des maquettes.

```powershell
cargo.exe run -p career-desktop --bin career-tracker-poc --locked -- --self-check --data-dir "./poc-data avec espaces"
cargo.exe run -p career-desktop --bin career-tracker-poc --locked -- --autostart-preview
```

`--self-check` vérifie la persistance hors GUI et quitte. `--autostart-preview` imprime la commande quotée sans accès au registre. Sans `--data-dir`, le POC utilise uniquement `phase0-data` à côté de son exécutable ; il n'accède pas au futur stockage de production. `--reminder` programme un seul rappel persistant à +10 s par dossier, avec l'identité toast `CareerTracker.Phase0` ; voir la recette installée avant de conclure à son affichage. `--smoke-seconds 3` termine automatiquement le POC pour une vérification de démarrage, sans valider les interactions.

Pour une recette de veille, `--reminder --reminder-delay-seconds 120` laisse deux minutes pour endormir Windows ; délai POC autorisé de 10 à 3600 secondes, sans report d'un rappel déjà créé dans le même dossier. Les scénarios assistés sont accessibles par `poc/Start-ManualValidation.ps1 -Scenario Window`, puis `Sleep` et `Suppressed`, avec un dossier synthétique par scénario. Ils laissent le POC ouvert pour l'observation humaine ; terminer via Quitter dans le tray entre deux scénarios. Voir les [étapes A à D](docs/POC-WINDOWS.md).

Les options `--autostart-enable` et `--autostart-disable` modifient réellement la valeur HKCU `CareerTracker` : leur exécution est réservée à la recette humaine expressément autorisée. Aucune activation automatique à l'installation.

La recette autostart P0.6 est validée : aller-retour réel autorisé via `poc/Verify-Autostart.ps1`, lancement à l'ouverture de session confirmé par l'utilisateur, désactivation/nettoyage vérifiés, puis absence de lancement à la connexion suivante confirmée par l'utilisateur. L'autostart reste désactivé. La [procédure reproductible](docs/POC-WINDOWS.md) reste disponible ; cette validation POC ne clôt pas la gate phase 0. Les pilotes attendent explicitement les commandes GUI avec Start-Process -Wait avant d'inspecter leur résultat.

Le POC de validation a été installé après autorisation sous `%LOCALAPPDATA%\CareerTrackerPhase0`. Son raccourci Démarrer « Career Tracker Phase 0 » porte l'identité toast `CareerTracker.Phase0`. Le test de notification a été accepté par Windows et l'utilisateur a confirmé la réception d'un toast ; les autres recettes humaines restent détaillées dans VALIDATION.md. Le POC installé n'est pas le produit final et son autostart n'est pas activé.

## Vérifications natives automatisées

Après compilation release, quitter toute instance POC puis exécuter dans une session Windows interactive :

```powershell
cargo build --workspace --release --locked
& .\poc\Verify-UI.ps1
& .\poc\Smoke-Windows.ps1 -CrashFirst
```

Le premier script émet des événements GPUI appui/relâchement dans la fenêtre réelle : compteur, Tab/Espace/Entrée, Tokio succès/erreur, choix de thème, dix fermetures/réouvertures et redimensionnement. Le second termine brutalement son seul processus synthétique, vérifie la ligne SQLite conservée puis teste le redémarrage, l'IPC et la sortie propre. Aucun ne touche au registre ou n'émet un toast. Les traces restent sous `target/`. Ces tests ne remplacent ni les DPI Windows réels, ni Narrateur, ni une comparaison visuelle aux SVG.

Le scheduler POC est isolé dans `infrastructure::poc_scheduler`, avec notifier injectable et échéance UTC explicite pour les tests. Les tests de notification utilisent un substitut en mémoire ; un succès de ces tests ne prouve pas l'affichage d'une notification Windows.

## Compiler l'installateur POC

Inno Setup 6.7.4 a été installé par utilisateur après autorisation explicite. Pour compiler l'artefact sans l'installer :

```powershell
cargo build --workspace --release --locked
& "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" .\poc\phase0.iss
```

Résultat : `target/poc-installer/CareerTrackerPhase0-Setup.exe`. Il installe par utilisateur, sans activation automatique de l'autostart ; les données sont conservées à la désinstallation. Aucune publication ou signature de code. Toute nouvelle installation ou désinstallation demandée à l'agent nécessite l'autorisation applicable ; le compiler seul ne l'exécute pas.

Si Clippy rencontre `LNK1104` sur une DLL de macro dans le cache existant, conserver les applications ouvertes et utiliser un dossier d'artefacts distinct :

```powershell
cargo clippy --workspace --all-targets --locked --target-dir target/quality -- -D warnings
```

Ne pas désactiver les warnings ni terminer l'éditeur pour contourner ce verrou. GPUI Kit 0.12.0 `test-support` n'est pas activé : sa résolution a échoué sur une dépendance publiée manquante (détail dans VALIDATION.md). Le lockfile applicatif et les versions GPUI restent inchangés.

## Licence

Career Tracker est distribué sous [licence MIT](LICENSE). Copyright © 2026 Kotsudes. Les dépendances et ressources tierces conservent leurs licences respectives.
