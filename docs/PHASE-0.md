# Phase 0 — POC et gate de faisabilité

## Conclusion documentaire (2026-12-06)
**GO validé pour Rust + GPUI Kit 0.12 : phase 0 clôturée.** La conclusion initiale uniquement documentaire est désormais complétée par les builds Windows MSVC debug/release, 13 tests, fmt et Clippy réussis localement et dans la [CI Windows distante](https://github.com/Kotsudes/career-tracket/actions/runs/47650581150). L'utilisateur a confirmé clavier, thèmes, Tokio succès/erreur sans blocage, redimensionnement, DPI, tray, cycle de vie, notifications et autostart positif/négatif. Narrateur reste non exécuté, écarté explicitement à sa demande ; actions riches toast reportées conformément au MVP. Les retours humains globaux ne sont pas des mesures automatisées détaillées. Voir [VALIDATION.md](VALIDATION.md), [DEPENDENCIES.md](DEPENDENCIES.md) et la [recette reproductible](POC-WINDOWS.md). La phase 1 n'est pas commencée.

Sources :
- [GPUI Kit installation (0.12)](https://gpui-kit.com/docs/installation/)
- [GPUI Kit démarrage](https://gpui-kit.com/docs/getting-started/)
- [GPUI Kit dépôt et skills](https://github.com/longbridge/gpui-kit)
- [GPUI Zed](https://github.com/zed-industries/zed/tree/main/crates/gpui)
- [tray-icon](https://docs.rs/tray-icon/latest/tray_icon/) : boucle Win32 active sur le thread propriétaire.
- [SQLx](https://docs.rs/sqlx/latest/sqlx/) : SQLite, runtimes et migrations.
- [notify-rust Windows](https://docs.rs/crate/notify-rust/latest/source/src/windows.rs)
- [Microsoft notifications desktop](https://learn.microsoft.com/en-us/windows/apps/windows-app-sdk/notifications/app-notifications/app-notifications-quickstart) : référence pour les contraintes d'activation, pas un exemple Rust directement réutilisable.
- [Microsoft Run keys](https://learn.microsoft.com/en-us/windows/win32/setupapi/run-and-runonce-registry-keys)

## P0.1 — Workspace et résolution des dépendances
Créer un workspace Cargo virtuel, resolver 3, membres `crates/domain`, `crates/application`, `crates/infrastructure`, `crates/desktop`. Commandes depuis une racine vide (hors documentation) :

```powershell
cargo new --lib crates/domain --vcs none
cargo new --lib crates/application --vcs none
cargo new --lib crates/infrastructure --vcs none
cargo new --bin crates/desktop --vcs none
```

Créer Cargo.toml racine avec `[workspace]`, `members` ci-dessus et `resolver = "3"`, puis les dépendances path entre crates. Renommer les packages avec préfixe `career-` et le binaire `career-tracker` pour éviter les collisions. Ajouter `.gitignore` (target, données, logs, backups), `rust-toolchain.toml` avec version exacte après test. GPUI Kit est le point d'entrée ; ne pas ajouter un second GPUI incompatible. Partir de `gpui-kit = "0.12"` selon docs officielles, vérifier features Windows et exemples de cette release. Ajouter SQLx avec sqlite/runtime-tokio/migrate/macros selon version, Tokio, tracing, chrono, uuid, serde, thiserror, anyhow, tray-icon, notify-rust, windows sous dépendances Windows lorsque pertinent. Différer les autres dépendances jusqu'à leur usage. Vérifier MSRV et licences. Générer Cargo.lock et inspecter `cargo tree -d` ; contrôler notamment les types GPUI et versions SQLite. Ne pas résoudre les incompatibilités avec un fork arbitraire.

## P0.2 — Fenêtre et runtime
Créer un écran POC avec texte, bouton et compteur en suivant l'exemple versionné GPUI Kit (`application`, `init`, `open_window`, `Render`). Tester focus clavier, redimensionnement, thème et 125/150 % DPI. `cargo run -p career-desktop` (adapter si nom de package différent). Exécuter une tâche Tokio sur runtime dédié maintenu en vie, renvoyer le résultat par canal vers le contexte GPUI ; pas de blocage UI. Tester erreur et arrêt propre.

Critère : build natif debug/release et fenêtre interactive réelle, résultat async affiché sans freeze.

## P0.3 — SQLite
Dans un dossier de données POC isolé, créer une migration `0001_poc.sql` avec table probe ; connecter via SqliteConnectOptions (create_if_missing, foreign_keys, WAL, busy_timeout) ; appliquer migrations, insérer, lire, modifier, supprimer via service. Fermer et relancer : une ligne conservée doit réapparaître. Tester rollback, réouverture et chemin contenant des espaces. Tests sur fichier temporaire, pas sur DB de production.

Critère : persistance et tests d'intégration verts ; aucun serveur requis.

## P0.4 — Tray et cycle de vie (bloquant)
Créer une icône via tray-icon sur thread Win32 disposant d'une boucle active. D'abord essayer le thread GPUI si compatible ; sinon thread Win32 dédié avec messages et canaux typés vers GPUI. Dernier recours Rust : Shell_NotifyIcon et fenêtre Win32 de messages. Ne pas lancer deux boucles UI bloquantes sur un même thread. Conserver les handles tray/menu. Les commandes sont Show, Hide, NewApplication et Quit. Fermer la fenêtre doit garder le processus et le scheduler actifs (masquer ou recréer la fenêtre selon API ; vérifier politique de quit GPUI). `--background` démarre sans fenêtre visible. Quit détruit proprement icône, runtime, connexion DB ; pas de processus fantôme. Tester redémarrage Explorer, dix cycles afficher/fermer, clic tray, arrêt session, lancement silencieux et double lancement. Instance unique : mutex nommé par utilisateur + IPC local pour transmettre Show et arguments ; acquisition et récupération après crash ; limiter accès à l'utilisateur courant.

Critère : icône réelle, menu utilisable, fermeture sans arrêt, réouverture, quit propre, instance unique. Si impossible, consigner les essais et bloquer la phase 1.

## P0.5 — Notifications et scheduler
Créer un port NotificationService. Première implémentation avec notify-rust, fallback windows-rs WinRT. Employer une identité propre à l'application, jamais celle de PowerShell. Tester en application installée si identité/raccourci requis ; valider en session Windows interactive. Programmer un rappel POC persistant à +10 s ; déclencher même fenêtre masquée, puis tester redémarrage et sortie de veille. Désactiver temporairement le mode Ne pas déranger pour test positif, vérifier que les rappels restent visibles dans l'app si Windows masque la bannière. Tester répétition sans doublon logique. Pour les actions riches, évaluer protocole URI enregistré et IPC vers instance active ou COM activator ; valider arguments et ne pas exécuter de commande arbitraire. Si boutons non fiables, MVP accepte toast simple + traitement dans l'app, à consigner explicitement ; le clic ouvrant la candidature est une amélioration si non validée.

Critère bloquant : une notification native réelle avec identité correcte et rappel durable fenêtre fermée. Actions toast interactives non bloquantes pour MVP.

## P0.6 — Démarrage Windows
Port AutoStartService : lire/écrire/supprimer uniquement la valeur `CareerTracker` sous HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run, commande `"<chemin exe installé>" --background`. Pas de HKLM ni élévation. Tester la construction et le quoting sans écrire au registre. Après autorisation, utiliser une installation POC isolée, activer/désactiver, vérifier après déconnexion/reconnexion, supprimer la valeur de test. L'OS peut différer le lancement, et l'utilisateur peut le désactiver dans Windows. Ne pas promettre fonctionnement ordinateur éteint.

Critère : lancement silencieux réel à l'ouverture de session, désactivation effective, nettoyage.

## P0.7 — Gate et preuves
Exécuter fmt, clippy, tests, build debug et release avec --locked ; CI Windows. Noter versions Rust, OS, SDK, dépendances, commandes, logs synthétiques, résultats dans VALIDATION.md. Les tests GUI et de session nécessitent un humain si agent headless. Tous les critères bloquants P0.1 à P0.6 doivent être validés avant phase 1. Si blocage durable, présenter alternatives ciblées et demander décision avant migration vers C# WPF/WinUI. Les seuls reports acceptables sont les actions riches des notifications et les améliorations explicitement classées non MVP.
