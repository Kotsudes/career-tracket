# Instructions pour les agents

## Mission
Construire Career Tracker conformément à docs/SPECIFICATION.md. Cible Windows 11 x64 MSVC, local-first, Rust, GPUI Kit. Lire docs/PHASE-0.md, docs/ROADMAP.md et docs/VALIDATION.md avant toute implémentation.

## Autonomie et contrôle
- Traiter le backlog dans l'ordre des dépendances ; poursuivre sans demander confirmation pour les décisions réversibles. Ne pas ignorer les gates. Si une tâche nécessite un test GUI humain, consigner le blocage et les étapes reproductibles ; travailler uniquement sur les tâches autorisées et indépendantes.
- Ne pas prétendre avoir exécuté un test absent. Distinguer vérifié par documentation, compilé, testé automatiquement, testé manuellement.
- Ne pas changer de stack sans décision explicite ; proposer WPF/WinUI seulement si les alternatives Rust échouent.
- Ne pas modifier le registre réel, installer de logiciel, publier une release ou envoyer des mails sans autorisation. Tester le démarrage automatique dans un mode isolé et demander une validation interactive pour le vrai test.
- Ne pas écraser les changements utilisateur, ne pas supprimer des données réelles ; aucun secret, CV réel ou contact réel dans Git, logs, fixtures, CI. Ne pas push automatiquement.

## Conventions
- Rust édition 2024, stable MSVC x64 ; verrouiller toolchain compatible et Cargo.lock. Pas de dépendance git flottante ; si nécessaire épingler une révision et justifier.
- Monolithe modulaire ; crates domain, application, infrastructure, desktop. Domaine indépendant de GPUI, SQLx et Windows. Ports dans application (ou domaine si véritable abstraction métier), adaptateurs dans infrastructure. Pas de backend HTTP ni d'authentification locale.
- Utiliser Result et erreurs typées ; anyhow seulement aux frontières ; pas de panic/unwrap en production sauf invariant explicitement justifié. Pas de blocage UI ni de block_on dans les callbacks GPUI. Pas de unsafe sans justification, invariant de sûreté et tests ciblés.
- Préférer composants GPUI Kit ; consulter la documentation correspondant à la version épinglée. Utiliser les skills officiels si installés. Respecter navigation clavier, focus, accessibilité, DPI, thèmes clair/sombre et états loading/empty/error.
- SQLite : requêtes paramétrées, migrations embarquées, transactions, FK activées pour chaque connexion, WAL et busy_timeout testés. Pas de migration destructive sans stratégie de récupération. Ne jamais copier uniquement un fichier SQLite vivant en WAL pour sauvegarder.
- Dates civiles (candidature/début) sans heure ; instants UTC pour rappels, entretiens et événements, zone IANA conservée si nécessaire ; conversion explicite côté UI.
- Documents immuables par version ; chemins relatifs générés par l'application ; import atomique avec nettoyage après échec ; pas d'écrasement du document envoyé.
- Pas de télémétrie, de requêtes externes ni d'envoi automatique par défaut. Templates sans exécution de code ni accès fichiers/réseau.

## Références graphiques permanentes
- Avant toute création ou modification d'écran, lire `docs/design/README.md`, `docs/design/DESIGN_SYSTEM.md`, `docs/design/UI_SPECIFICATION.md` et analyser le SVG correspondant dans `docs/design/mockups/` (source XML acceptable). Ces treize maquettes sont les références visuelles officielles ; ne pas leur substituer une autre proposition graphique.
- Reproduire les écrans en composants GPUI natifs, en privilégiant les composants officiels GPUI Kit adaptés. Ne jamais afficher un SVG de maquette comme interface finale et ne pas importer ses exemples fictifs en données de production.
- Respecter couleurs, typographie, espacements, dimensions, densité et hiérarchie. Centraliser tokens, thèmes et composants partagés ; ne pas dupliquer les styles. Utiliser les tokens sémantiques dans les vues et réserver les couleurs littérales à la définition du thème. Conserver les contraintes de cycle de vie, focus et accessibilité des composants du kit.
- Prendre en charge clair/sombre/système, redimensionnement, DPI Windows, clavier et focus visible. Prévoir les états chargement, erreur, succès, validation, désactivation et liste vide. Les réglages système réels restent soumis aux autorisations ci-dessus.
- La spécification fonctionnelle prime en cas de contradiction ; préserver autant que possible le dessin initial. Documenter chaque écart justifié dans `docs/VALIDATION.md`, notamment les contraintes de rendu natif Windows et les fonctionnalités explicitement hors MVP.
- L'absence de `node_repl` ou de pilotage graphique ne bloque pas les tâches indépendantes : analyser le XML, compiler, tester et préparer la recette humaine exacte. Ne pas confondre test GPUI headless, test de processus natif et validation visuelle humaine. Ne jamais franchir une gate de phase 0 encore ouverte.

## Particularités de validation découvertes
- Le backend Windows GPUI 0.3.15 ne masque pas via `App::hide()` : le POC conserve sa vue et recrée la fenêtre, avec `QuitMode::Explicit`. Ne pas supprimer ce comportement sans refaire les tests de cycle de vie.
- `Window::dispatch_keystroke` émet un appui ; les boutons GPUI activent au relâchement. Tout pilote natif doit aussi émettre le `KeyUpEvent` correspondant. Les scripts POC n'injectent pas d'entrée système et ne valident pas les pixels ou les DPI réels.
- Au 2026-12-06, `gpui-kit 0.12.0/test-support` ne se résout pas sur le registre consulté (proptest 1.12 / rand_xorshift ^0.5). Consigner ce blocage et réévaluer les versions officielles avant une future activation ; ne pas ajouter de fork ou deuxième GPUI pour le masquer.
- Si une DLL de macro dans target est verrouillée (`LNK1104`), utiliser un dossier Cargo distinct tel que `--target-dir target/quality`. Ne pas terminer un processus utilisateur ni nettoyer arbitrairement son cache.
- Pour piloter les commandes du binaire Windows GUI depuis PowerShell, attendre explicitement leur processus avec `Start-Process -Wait -PassThru` et contrôler son ExitCode. Ne pas lire le registre immédiatement après un simple appel `& exe` ni considérer un `$LASTEXITCODE` antérieur comme preuve du résultat.
- Après une nouvelle session Windows, réinitialiser le Developer PowerShell du Visual Studio existant si `msvcrt.lib` est introuvable. Ce défaut de bibliothèques d'environnement est distinct d'une DLL de macro verrouillée ; changer de dossier target ne le corrige pas et ne justifie pas une nouvelle installation de logiciel.
- Si le profil PowerShell enveloppe `cargo` dans une fonction et perd le séparateur `--`, appeler `Initialize-MSVC` puis `cargo.exe` directement pour Clippy ou cargo run. Ne pas modifier le profil utilisateur pour contourner ce problème.

## Definition of done
Career Tracker est une application personnelle, locale et mono-utilisateur. Privilégier la livraison et des vérifications proportionnées ; aucun objectif chiffré de couverture.

- Après chaque tâche de code, exécuter depuis la racine `cargo check --workspace --locked` et `cargo fmt --all`. Un build debug reste utile pour lancer une recette GUI ; une compilation release est réservée à une livraison.
- Après une modification métier, exécuter seulement les tests ciblés pertinents. Priorité aux règles complexes, migrations/persistance SQLite, rappels, versions immuables des CV et sauvegarde/restauration, avec les cas d'échec qui protègent réellement les données.
- Ne pas ajouter systématiquement de tests pour les CRUD simples, getters, composants graphiques ou opérations triviales. Éviter la duplication entre couches. Conserver les tests existants pertinents, sans les réécrire sans nécessité.
- Privilégier la recette manuelle des interfaces. Les pilotes natifs existants restent disponibles pour diagnostiquer une régression ; ne pas en créer ni les relancer systématiquement pour chaque écran. Une validation visuelle indispensable reste distincte d'une compilation et d'un test de processus.
- Réserver Clippy global et la suite complète aux fins de phase. Ne les répéter qu'après une correction ou un nouveau risque pertinent ; aucune désactivation silencieuse de test ou warning. La CI courante vérifie check/fmt ; les contrôles complets de fin de phase et le build de livraison sont déclenchables explicitement.
- Consigner seulement l'implémentation, les résultats réellement obtenus, les limites utiles et la prochaine action dans VALIDATION.md ; actualiser les cases réellement terminées de ROADMAP.md. Ne pas relire intégralement le dépôt ou les spécifications à chaque tâche : lire les sections et sources concernées.

Contrôles de fin de phase :

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo check --workspace --locked
```

Une tâche est terminée lorsque le comportement prévu est implémenté, check/fmt et les tests ciblés nécessaires passent, les éventuelles validations humaines requises sont reçues, et les documents utiles sont actualisés. Si un contrôle échoue, corriger ou consigner le blocage. Ne jamais déclarer réussi un contrôle non exécuté. Faire des commits cohérents uniquement si le workflow utilisateur l'autorise.
