# Dépendances verrouillées

Résolution du 2026-12-06, Rust 1.100.1 MSVC x64, édition 2024, resolver 3. `Cargo.lock` fait autorité pour toutes les dépendances ; utiliser `--locked`. Aucune dépendance git ni patch de fournisseur.

| Dépendance directe | Version résolue | MSRV déclarée dans Cargo metadata | Licence déclarée |
|---|---|---|---|
| gpui-kit | 0.12.0, exigence exacte | non déclarée | Apache-2.0 |
| sqlx | 0.8.6 | non déclarée | MIT OR Apache-2.0 |
| tokio | 1.54.1 | 1.85 | MIT |
| tray-icon | 0.21.3 | 1.71 | MIT OR Apache-2.0 |
| notify-rust | 4.19.0 | 1.89 | MIT OR Apache-2.0 |
| windows-sys | 0.61.2 | 1.71 | MIT OR Apache-2.0 |
| winreg | 0.56.0 | 1.60 | MIT |
| thiserror | 2.0.21 | 1.77 | MIT OR Apache-2.0 |
| anyhow | 1.0.105 | 1.68 | MIT OR Apache-2.0 |
| tempfile (tests) | 3.27.0 | 1.63 | MIT OR Apache-2.0 |

GPUI Kit réexporte GPUI ; aucune dépendance directe à un deuxième moteur. Le graphe Windows actif utilise un seul `gpui-pre` 0.3.15 et `gpui-base`, `gpui-component`, `gpui-kit-assets` 0.12.0. Le kit inclut aussi des dépendances optionnelles dans le lockfile : leur présence ne signifie pas que le backend Fast ou une cible Linux est compilé. Les features par défaut du kit conservent ses composants et assets.

SQLx est limité à SQLite/runtime-tokio/migrate/macros, sans pilote serveur ni TLS. Un seul `libsqlite3-sys` 0.30.1 est résolu (partagé entre macro et runtime). Les doublons `windows-sys`, `thiserror`, `base64`, etc. appartiennent aux dépendances transitives ; aucun type GPUI incompatible ne traverse les frontières du POC.

La recommandation documentaire GPUI Kit est Rust >= 1.92 ; la compilation du graphe sur le toolchain verrouillé est la preuve de compatibilité utilisée ici, sans prétendre avoir testé les toolchains plus anciens. Le domaine de phase 1 dépend de chrono, uuid, url et thiserror, sans GPUI, SQLx ni API Windows. Les ports sont dans application, les adaptateurs dans infrastructure et la composition/UI dans desktop. Les instants POC restent des secondes Unix UTC ; le produit utilise des types de dates civiles et instants UTC distincts.

Ajouts directs de phase 1, tous déjà présents dans le lockfile transitif : [chrono 0.4.45](https://docs.rs/chrono/0.4.45/chrono/) (std/now), [uuid 1.29.3](https://docs.rs/uuid/1.29.3/uuid/) (v4), url 2.5.9 et serde_json 1.0.154. Versions exactes dans le manifest racine ; aucun changement de version de dépendance transitive lors de la résolution offline, seulement les nouveaux liens entre packages du workspace. Les signatures locales url::Url::parse/has_host et des API GPUI Kit/SQLx 0.8.6 ont été consultées ; les pages web sidebar/input/url étaient indisponibles lors de cette lecture, sans substitution d'une API d'une autre version. SHGetKnownFolderPath et CoTaskMemFree sont employés via windows-sys 0.61.2 avec les features Shell/Com, justification de sûreté dans storage.rs et test Windows de résolution sans initialisation du dossier produit.

L'inventaire `cargo metadata` contient aussi des licences BSD, Unicode-3.0 et MPL-2.0 (notamment dwrote/option-ext ; cbindgen est présent pour d'autres branches du graphe). Les alternatives MIT/Apache sont disponibles pour les expressions comportant GPL/LGPL. Aucune source tierce n'a été modifiée. Ce relevé des déclarations ne remplace pas la préparation des notices et l'analyse du graphe effectivement distribué avant une release. Le code Career Tracker est sous licence MIT (LICENSE) ; les packages restent `publish = false`.

Commandes de réinspection :

```powershell
cargo metadata --format-version 1 --locked --offline
cargo tree --locked -d
cargo tree --locked -i gpui-pre
cargo tree --locked -i libsqlite3-sys
```

API vérifiées dans les sources crates.io téléchargées correspondant à ces versions : `gpui-kit/src/lib.rs`, GPUI `app.rs`/`window.rs`, backend Windows `platform.rs`, tray-icon `lib.rs`/backend Windows, SQLx SQLite `options/mod.rs`, notify-rust `windows.rs`/`notification.rs`. Les signatures locales ont priorité sur les recettes des skills en cas de divergence (notamment `AsyncApp::update` et le nom de la macro `test`).

Références : [installation GPUI Kit 0.12.0](https://gpui-kit.com/docs/installation/), [tray-icon 0.21.3](https://docs.rs/tray-icon/0.21.3/tray_icon/), [SQLx 0.8.6](https://docs.rs/sqlx/0.8.6/sqlx/), [notify-rust 4.19.0](https://docs.rs/notify-rust/4.19.0/notify_rust/).
