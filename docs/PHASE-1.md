# Fondations et recette du shell

La phase 0 est validée sur son commit de référence. Les validations de son POC ne remplacent pas la recette visuelle du nouveau shell.

## Architecture et stockage

Le graphe est `application -> domain`, `infrastructure -> application/domain`, `desktop -> application/infrastructure/domain`. Les valeurs métier (UUID, nom normalisé, date civile, instant UTC, statut et brouillon de candidature) ne dépendent ni de GPUI ni de SQLx ou des API Windows. Les ports de catalogue, candidature, préférences, résumé et horloge sont dans application. Les adaptateurs SQLx et l'horloge système sont dans infrastructure ; les services acceptent une horloge injectée.

- Produit : `career-tracker.exe`. Racine par défaut résolue avec `SHGetKnownFolderPath(FOLDERID_LocalAppData)`, puis `CareerTracker/{data,resumes,attachments,backups,logs,cache}`. Base `data/career-tracker.sqlite`.
- POC conservé : `career-tracker-poc.exe`. Options et migrations de phase 0 distinctes, base `phase0.sqlite`. L'installateur POC conserve son nom installé historique `career-tracker.exe` dans CareerTrackerPhase0 ; il embarque désormais le binaire POC explicite. Aucune réinstallation nécessaire pour le développement du produit.
- `--data-dir` désigne la racine isolée complète. Un marqueur `.career-tracker-scope` interdit de réutiliser le dossier de l'autre namespace. Les anciennes bases POC sont détectées avant écriture du marqueur. Aucune migration des données POC vers le produit.
- Les commandes de contrôle produit exigent explicitement `--data-dir` ; les options POC sont refusées par le produit.

Les migrations produit `migrations/product/0001_schema.sql` et `0002_seed.sql` sont embarquées et suivies par build.rs. Le schéma couvre les quinze tables MVP (hors attachments post-MVP), les index et FK, les contraintes d'état/dates/JSON/montants/chemins, l'immuabilité des versions CV et de l'historique de statuts. Les dix catégories, huit règles de rappel et préférences sont initialisées une seule fois sans écraser les modifications à la réouverture. Ce seed n'active aucun autostart, sauvegarde ou scheduler réel.

Les instants ont le format canonique UTC `AAAA-MM-JJTHH:MM:SS.mmmZ`, les dates civiles `AAAA-MM-JJ`. Les entretiens conservent une colonne de zone ; sa validation IANA et les règles de calcul appartiennent à la phase entretiens/rappels. Une connexion produit active FK, WAL et busy_timeout de deux secondes ; chaque création de candidature et son historique initial sont dans une seule transaction. Les ports de phase 1 sont les fondations nécessaires, pas l'intégralité des CRUD, filtres et règles des phases suivantes.

## Contrôles

Utiliser le Developer PowerShell du Visual Studio existant. Si le profil définit une fonction `cargo`, employer `cargo.exe` pour conserver le séparateur `--` transmis à Clippy. Ne pas arrêter l'éditeur si son cache Cargo est verrouillé.

```powershell
$env:CARGO_TARGET_DIR = Join-Path $PWD 'target/quality'
cargo.exe fmt --all -- --check
cargo.exe check --workspace --locked
cargo.exe build --workspace --locked
& .\poc\Verify-Shell.ps1 -TargetDir target/quality
& .\poc\Verify-Storage.ps1 -TargetDir target/quality
& .\poc\Verify-UI.ps1 -TargetDir target/quality -Configuration debug
& .\poc\Smoke-Windows.ps1 -TargetDir target/quality -Configuration debug -CrashFirst
```

Les deux derniers scripts exigent l'absence d'une instance POC ou Career Tracker existante et vérifient le POC conservé. Ils n'agissent pas sur le registre. Le pilote du shell vérifie les événements natifs GPUI dans une vraie fenêtre, séparément sur un dossier valide et sur un fichier synthétique refusé comme dossier. Il ne valide pas les pixels, le Narrateur ou les DPI Windows réels. Seuls les résultats effectivement exécutés figurent dans VALIDATION.md.

Ces pilotes sont disponibles pour diagnostic, sans exécution systématique. La stratégie actualisée dans AGENTS.md réserve les tests ciblés aux changements métier, les suites globales et Clippy à la fin de phase, et release aux livraisons. Dans Actions > Windows quality > Run workflow, `phase_checks=true` lance les contrôles complets ; `delivery_build=true` compile une livraison sans la publier. Un push ordinaire exécute seulement check/fmt et le cache Cargo. Une étape conditionnelle non sélectionnée n'est jamais présentée comme réussie.

## Recette humaine indispensable pour T1.4

Depuis la racine, après compilation, lancer une fenêtre du produit sur une nouvelle racine synthétique :

```powershell
$shellData = Join-Path $PWD ('target/shell-manual ' + [guid]::NewGuid().ToString('N'))
$shellExe = Join-Path $PWD 'target/quality/debug/career-tracker.exe'
$shellProcess = Start-Process -FilePath $shellExe -ArgumentList ('--data-dir "' + $shellData + '"') -WindowStyle Normal -PassThru
```

1. À 1200×760, comparer la structure à dashboard.svg et settings.svg : sidebar, hiérarchie, marges, couleurs, lisibilité et état sélectionné. Les données fictives des SVG doivent être absentes.
2. Parcourir les neuf destinations par clic, puis Tab/Shift+Tab et Entrée/Espace. Ctrl+Tab et Ctrl+Shift+Tab parcourent aussi les destinations. La sélection et le titre doivent rester cohérents, le focus visible.
3. Dans Paramètres, choisir Clair/Sombre/Système. F5 recharge les préférences persistées. Quitter avec Ctrl+Q puis relancer avec le MÊME shellData : le choix doit être conservé. Pour Système, modifier manuellement l'apparence Windows, constater le suivi puis restaurer le réglage initial.
4. Réduire à 900×600, puis agrandir : navigation compacte avec noms/infobulles, aucun chevauchement ni focus tronqué. Vérifier 125 % et 150 % dans Paramètres Windows > Système > Affichage > Mise à l'échelle, puis restaurer le réglage initial.
5. Fermer par X puis relancer ; Ctrl+Q termine aussi le produit. Le tray, l'autostart et le scheduler du produit seront intégrés à T5.4 : ne pas leur attribuer le comportement du POC installé.

Narrateur reste écarté à la demande explicite de l'utilisateur ; aucune conformité lecteur d'écran revendiquée. Rapporter séparément les points effectués et les anomalies. T1.4 ne sera cochée qu'après le retour humain ; la phase 2 dépend des fondations complètes.

## Écarts maîtrisés des maquettes

La décoration native Windows est conservée pour déplacement, Snap Layouts et boutons système ; elle remplace la barre illustrée de 36 DIP. La largeur compacte du Sidebar officiel est 48 DIP au lieu des ~64 proposés. Les boutons natifs du kit remplacent ses SidebarMenuItem pour garantir Tab/Espace/Entrée dans la version épinglée, tout en conservant le conteneur Sidebar. Les tokens de palette sont partagés avec le POC, les ratios géométriques centralisés dans metrics.rs. Le primaire sombre utilise l'ajustement AA documenté en phase 0.

Recette humaine reçue : points confirmés, puis deux corrections demandées et validées séparément. Les boutons développés utilisent une ligne de contenu pleine largeur alignée à gauche (le label interne du kit est centré) ; seules les icônes du mode compact restent centrées. L'état vide des candidatures occupe toute la cellule du tableau, avec titre et description centrés. T1.4 est validée.

T1.4 fournit le shell, le formulaire d'apparence, les composants d'état vide et un tableau vide borné. Les vues métier sont des espaces de navigation fondés sur des comptages SQLite réels ; les tableaux peuplés/virtualisés, CRUD, KPI et filtres suivront leurs phases. La recherche est désactivée tant que la liste métier n'est pas implémentée. Aucune commande ne simule un enregistrement ou n'annonce une réussite fictive.
