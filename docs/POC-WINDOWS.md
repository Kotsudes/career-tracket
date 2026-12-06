# Recette humaine de la phase 0

Cette procédure est à exécuter dans une session Windows interactive. Aucun résultat ci-dessous n'est acquis par sa seule rédaction. Consigner date, build Windows, GPU, écrans/DPI, commande, observation et résultat dans VALIDATION.md. N'utiliser que des données synthétiques. Ne pas lancer deux campagnes simultanées : l'instance POC est unique par utilisateur, tous dossiers et sessions Windows confondus.

## Campagne assistée des validations restantes

`poc/Start-ManualValidation.ps1` ouvre le POC installé dans un NOUVEAU dossier sous target et écrit `session.json` avec scénario, PID et chemin de données. Le script ne déduit aucune validation humaine de son lancement. Il refuse de démarrer si un POC existe déjà ; terminer le scénario courant avec **Quitter** dans le tray avant le suivant. L'autostart et les réglages Windows ne sont jamais modifiés par ce script.

### A — Fenêtre, clavier, thèmes, DPI et tray

```powershell
& .\poc\Start-ManualValidation.ps1 -Scenario Window
```

- A1 : lire les textes, incrémenter à la souris puis Ctrl+I, parcourir avec Tab/Shift+Tab et activer avec Espace/Entrée. Le focus doit être visible. Vérifier les noms des boutons avec Narrateur ; noter toute limitation.
- A2 : lancer Tokio, continuer à incrémenter et redimensionner pendant l'attente, vérifier le résultat puis l'erreur simulée et la récupération. Le compteur doit rester utilisable.
- A3 : vérifier Clair, Sombre puis Système. Modifier manuellement l'apparence Windows, vérifier que Système suit et qu'un choix explicite reste fixe ; restaurer le réglage initial.
- A4 : dans Paramètres Windows > Système > Affichage > Mise à l'échelle, vérifier 125 % puis 150 % (100/200 % et plusieurs écrans en complément selon le matériel). Réduire/agrandir, vérifier texte, boutons, défilement et focus sans éléments tronqués. Restaurer l'échelle initiale. Ces manipulations sont humaines, pas simulées par le pilote natif.
- A5 : fermer par X, retrouver l'icône (éventuellement dans les icônes masquées), rouvrir par clic gauche, retrouver le compteur. Tester Afficher, Masquer et Nouvelle candidature (accusé de réception POC). Les dix cycles programmatiques restent une preuve distincte du chemin X/clic réel.
- A6 : enregistrer les travaux ouverts, puis Gestionnaire des tâches > Explorateur Windows > Redémarrer. L'icône doit réapparaître et ses commandes fonctionner. Aucun redémarrage d'Explorer n'est effectué par l'agent.
- A7 : choisir Quitter et vérifier la disparition du processus/icône ; relancer pour vérifier Ctrl+Q. Ne pas confondre fermer par X et quitter.

Répondre avec les identifiants testés et le résultat (par exemple « A1–A5 OK ; A6 non testé ; A7 problème : … »). Un retour global ne valide pas les étapes non effectuées.

### B — Reprise après veille et identité du toast

Avant de lancer B, terminer A et préparer la commande de veille Windows. Le délai allongé est réservé à la recette POC ; il conserve une échéance UTC et ne change pas les règles métier.

```powershell
& .\poc\Start-ManualValidation.ps1 -Scenario Sleep
```

Le POC démarre sans fenêtre et programme le rappel dans environ deux minutes. Mettre Windows en veille dès le lancement, laisser l'ordinateur en veille au moins trois minutes puis le réveiller. Observer le toast, relever son nom d'application exact et ouvrir le POC par le tray : le rappel doit être conservé. Signaler séparément « B1 toast après reprise », « B2 nom affiché » et « B3 rappel visible ». Ne pas mettre automatiquement la machine en veille depuis l'agent. Le dossier/PID et les logs sont indiqués par le script ; --self-check permet ensuite de lire l'état persistant.

### C — Bannière masquée par Windows

Terminer B avec Quitter, activer manuellement Ne pas déranger pour le test puis :

```powershell
& .\poc\Start-ManualValidation.ps1 -Scenario Suppressed
```

Attendre au moins trente secondes : le rappel doit devenir visible dans la fenêtre même si Windows masque la bannière. Rapporter le résultat C1, quitter le POC et restaurer l'état initial de Ne pas déranger. La livraison acceptée par Windows ne doit pas faire disparaître le rappel de l'interface.

### D — Fermeture de session avec le POC actif

Lancer à nouveau le scénario Window, fermer sa fenêtre par X en conservant le processus/tray, enregistrer les travaux puis fermer/réouvrir la session manuellement. L'autostart reste désactivé : le POC doit être absent après reconnexion et un lancement manuel doit fonctionner, sans ancien verrou d'instance. Rapporter D1. Cette recette vérifie le processus actif à l'arrêt de session ; ne pas la déduire d'un test où le POC était déjà quitté.

La CI hébergée reste distincte : aucun remote Git n'est configuré dans ce dépôt. Le workflow Windows est présent, mais aucune exécution distante ni aucun push ne sont effectués automatiquement.

## Compilation et persistance

Depuis la racine :

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --locked
cargo build --workspace --release --locked
$pocData = Join-Path (Get-Location) ("poc-data recette " + [guid]::NewGuid().ToString('N'))
& .\target\debug\career-tracker-poc.exe --self-check --data-dir "$pocData"
& .\target\debug\career-tracker-poc.exe --self-check --data-dir "$pocData"
```

Les deux exécutions doivent afficher la même ligne synthétique conservée. Les tests automatisés couvrent aussi migration, CRUD, rollback, FK/WAL/timeout sur deux connexions et contention réelle. Ne pas effacer de dossier pour recommencer : choisir un nouvel identifiant.

Smoke automatique avec deux vrais processus, en session interactive hors sandbox :

```powershell
& .\poc\Smoke-Windows.ps1
& .\poc\Smoke-Windows.ps1 -CrashFirst
& .\poc\Verify-UI.ps1
```

Il démarre le release sans fenêtre, transmet NewApplication depuis un deuxième processus, attend un handle de fenêtre visible, demande automatiquement Quitter après dix secondes et exige code 0, rectangle tray confirmé par Windows Shell et stderr vide. Les traces synthétiques restent sous `target/smoke <identifiant>`. Aucun clic, contenu visuel, rappel ou registre n'est validé par ce smoke.

`-CrashFirst` prépare une ligne SQLite synthétique, démarre un premier POC et confirme son IPC avant de terminer son seul PID. Il vérifie la ligne réouverte puis refait le smoke avec le même dossier ; aucun processus préexistant n'est terminé. `Verify-UI.ps1` ouvre la surface POC et émet les événements GPUI clavier pour vérifier le compteur, l'attente Tokio, les erreurs, les thèmes, dix cycles de fenêtre et un redimensionnement. Il exige un marqueur final PASS, code 0 et stderr vide ; watchdog de vingt secondes dans le POC, trente dans le script. Ne pas utiliser `--verify-ui` avec `--background`, `--reminder` ou `--smoke-seconds`.

## Fenêtre, clavier, Tokio et cycle de vie

```powershell
& .\target\debug\career-tracker-poc.exe --data-dir "$pocData"
```

1. Vérifier texte, compteur, les trois sondes et les choix Clair/Sombre/Système. Cliquer Incrémenter, puis Ctrl+I : le compteur augmente à chaque action.
2. Parcourir les boutons avec Tab/Shift+Tab, vérifier le focus visible et activer avec Espace/Entrée. Vérifier aussi les noms avec Narrateur. Consigner séparément toute touche non prise en charge.
3. Cliquer Tester Tokio, puis incrémenter pendant les deux secondes d'attente et redimensionner. Le résultat doit arriver sans freeze. Cliquer Tester une erreur puis retenter le succès ; le résultat d'erreur doit être récupérable.
4. Sélectionner Clair, Sombre puis Système et modifier le thème système : seul Système doit suivre automatiquement. Réduire jusqu'à la taille minimale ; texte et focus doivent rester utilisables, avec défilement si nécessaire. Pour la future recette produit, comparer aux SVG à 1200×760 et 900×600 ; le POC conserve son minimum isolé. Répéter à 100/125/150/200 % dans Paramètres Windows > Système > Affichage > Mise à l'échelle, ainsi qu'en déplaçant entre deux écrans de DPI différents. Restaurer les réglages initiaux.
5. Fermer par X. Le processus et le tray doivent rester actifs. Clic gauche sur le tray ou menu Afficher : retrouver le même compteur. Répéter dix cycles. Menu Masquer doit fermer la surface sans arrêter le processus. Nouvelle candidature affiche uniquement l'accusé de réception POC.
6. Dans un deuxième PowerShell, exécuter la même commande puis avec `--new-application`. Le deuxième processus doit sortir, la fenêtre existante doit s'ouvrir et le message POC apparaître. Vérifier dans le Gestionnaire des tâches qu'il reste un seul `career-tracker.exe`.
7. Choisir Quitter dans le tray. Vérifier disparition de l'icône et du processus en moins de cinq secondes. Relancer puis vérifier Ctrl+Q. Tester aussi l'arrêt de session après fermeture de fenêtre.
8. Relancer avec `--background` : aucune fenêtre produit. Pour le lancement sans console, utiliser le build release (sous-système Windows). Ouvrir depuis le tray, puis quitter.
9. Pour Explorer, après avoir enregistré les travaux dans les autres applications : Gestionnaire des tâches > Explorateur Windows > Redémarrer. Vérifier que l'icône réapparaît et fonctionne ; le backend tray gère TaskbarCreated, mais ce scénario reste à observer.
10. Pour le crash, relever uniquement le PID POC dans le Gestionnaire des tâches puis terminer cette tâche, relancer et refaire le double lancement. Ne terminer aucun autre processus. Le test automatique vérifie déjà la libération du mutex après fermeture des handles ; il ne remplace pas ce crash réel.

L'IPC utilise un mutex `Global` et un pipe nommés avec le SID courant, une DACL limitée à ce SID et le refus des clients distants. Seuls Show et NewApplication sont acceptés, aucun chemin ni commande système. La séparation entre deux comptes Windows et l'unicité entre sessions simultanées nécessitent une recette supplémentaire ; elles n'ont pas été testées automatiquement. En seconde session du même utilisateur, Show s'adresse à l'instance dans sa session d'origine ; il ne déplace pas sa fenêtre vers une autre session.

## Toast avec identité installée, rappel et veille

L'agent ne doit ni installer Inno Setup ni lancer l'installateur sans autorisation. Pendant la campagne du 2026-12-06, les deux installations ont été autorisées séparément, puis exécutées ; Inno Setup 6.7.4 est maintenant disponible par utilisateur. Pour recompiler sans réinstaller :

```powershell
$innoCompiler = Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'
& $innoCompiler .\poc\phase0.iss
```

Après autorisation explicite, lancer `target\poc-installer\CareerTrackerPhase0-Setup.exe` si une réinstallation est nécessaire. Cette installation par utilisateur crée un raccourci Démarrer avec AppUserModelID `CareerTracker.Phase0`, sans activer l'autostart. Installation et métadonnée du raccourci ont été contrôlées dans cette session ; la désinstallation et la recette Windows complète restent à faire.

```powershell
$pocExe = Join-Path $env:LOCALAPPDATA 'CareerTrackerPhase0\career-tracker.exe'
$toastData = Join-Path $env:LOCALAPPDATA ("CareerTrackerPhase0\recette " + [guid]::NewGuid().ToString('N'))
& $pocExe --data-dir "$toastData" --reminder
```

1. Désactiver temporairement Ne pas déranger pour le test positif. Fermer la fenêtre avant dix secondes. Vérifier le toast natif portant le nom **Career Tracker Phase 0**, jamais Windows PowerShell, et sa présence dans le centre de notifications. Noter le nom affiché et l'heure ; un retour `show()` sans erreur ne prouve pas l'affichage.
2. Ouvrir depuis le tray : le rappel doit rester visible indépendamment de la livraison. Quitter et relancer avec le même dossier et `--reminder` ; aucun nouveau rappel logique ne doit être créé, ni nouveau toast après livraison persistée.
3. Avec un NOUVEAU dossier, programmer le rappel puis quitter avant dix secondes. Attendre quinze secondes, relancer avec le même dossier sans `--reminder` : le rappel doit être rattrapé.
4. Avec un nouveau dossier, programmer, fermer la fenêtre puis mettre Windows en veille avant dix secondes. Reprendre après au moins trente secondes : vérifier le rattrapage.
5. Avec un nouveau dossier et Ne pas déranger activé, vérifier que le rappel apparaît dans la fenêtre même si aucune bannière n'est présentée. Restaurer ensuite le réglage initial.

Le POC fait au plus trois tentatives de livraison par processus, espacées de trente secondes en cas d'erreur ; la ligne reste conservée. Un crash entre émission du toast et écriture DB peut répéter le toast. Pas de lease multi-worker ni d'exactly-once promis ; ces mécanismes métier appartiennent à la phase 5. Les actions riches et l'activation par clic toast ne sont pas implémentées ni validées ; toast simple retenu pour le MVP si sa recette réussit.

## Autostart : recette nécessitant une autorisation explicite

Les commandes suivantes modifient réellement le registre. Ne les exécuter qu'après autorisation pour cette recette, avec le POC installé et aucun autre Career Tracker configuré. Le POC refuse de remplacer ou retirer une valeur pointant vers un autre exécutable.

L'aller-retour réel a été autorisé et exécuté le 2026-12-06 : activation, commande REG_SZ vérifiée, lecture, désactivation et statut final None. Pour reproduire cet aller-retour sans déconnexion et en laissant l'autostart désactivé :

```powershell
& .\poc\Verify-Autostart.ps1
```

Ce script refuse une valeur préexistante et ne touche aucune autre entrée Run. Il attend explicitement chaque processus du binaire GUI avant de lire son effet et effectue le nettoyage dans finally. Le lancement à l'ouverture de session a été confirmé par l'utilisateur après la recette suivante ; l'autostart a ensuite été désactivé et sa valeur supprimée. L'utilisateur a ensuite confirmé l'absence de lancement à la connexion suivante : P0.6 est validé pour le POC, laissé désactivé. Les commandes ci-dessous permettent de reproduire la recette complète ; aucune réactivation supplémentaire n'est nécessaire pour clôturer cette campagne.

```powershell
$pocExe = Join-Path $env:LOCALAPPDATA 'CareerTrackerPhase0\career-tracker.exe'
$activation = Start-Process -FilePath $pocExe -ArgumentList '--autostart-enable' -WindowStyle Hidden -Wait -PassThru
if ($activation.ExitCode -ne 0) { throw 'Activation autostart refusée ; ne pas fermer la session.' }
Get-ItemPropertyValue 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name CareerTracker
```

La valeur doit être `"<chemin installé>" --background`. Quitter le POC, enregistrer les travaux ouverts, se déconnecter puis se reconnecter manuellement. Attendre le lancement éventuel différé par Windows ; vérifier tray présent, aucune fenêtre et aucune console. Ouvrir depuis le tray. Les données par défaut restent dans `CareerTrackerPhase0\phase0-data`.

```powershell
$pocExe = Join-Path $env:LOCALAPPDATA 'CareerTrackerPhase0\career-tracker.exe'
$desactivation = Start-Process -FilePath $pocExe -ArgumentList '--autostart-disable' -WindowStyle Hidden -Wait -PassThru
if ($desactivation.ExitCode -ne 0) { throw 'Désactivation autostart refusée ; vérifier la valeur avant de continuer.' }
& $pocExe --autostart-status | Out-String
```

Le statut doit être `None`. Quitter, refaire la déconnexion/reconnexion : aucun lancement. Vérifier la disparition de la seule valeur `CareerTracker` avant de désinstaller le POC via Paramètres > Applications. Les données sont conservées. Ne supprimer aucun dossier de données réel ni aucune autre valeur du registre. Les deux déconnexions/reconnexions et la désinstallation ne sont pas exécutées par l'agent ; l'aller-retour registre et son nettoyage seuls le sont.
