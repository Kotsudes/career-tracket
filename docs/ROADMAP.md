# Roadmap agent — backlog exécutable

Cocher uniquement après critères d'acceptation réellement vérifiés. Reporter les commandes et résultats dans VALIDATION.md. Une tâche non cochée peut être partiellement réalisée ; noter le reste. Priorité P0 = gate, P1 = MVP, P2 = version 1.0, P3 = évolution. Dépendances : phase 0 -> 1 -> 2 ; 3/4 après 2 ; 5 après 3 ; 6 après 3 et 5 ; 7 après toutes les phases MVP. Une phase peut être découpée en PR sans publier ni push sans autorisation.

## Phase 0 — POC Windows (P0)
- [x] P0.1 Workspace, toolchain et dépendances verrouillées. AC : résolution et builds Windows debug/release exécutés, un seul GPUI ; voir VALIDATION.md.
- [x] P0.2 Fenêtre GPUI et tâche async. AC : interaction, DPI, résultat async, aucune UI bloquée ; retours humains consignés, Narrateur écarté explicitement par l'utilisateur.
- [x] P0.3 SQLite. AC : migrations, CRUD, rollback, réouverture, contraintes et contention testés sur fichiers isolés.
- [x] P0.4 Tray, cycle de vie, instance unique. AC : preuves automatiques et confirmation humaine du cycle de vie ; voir VALIDATION.md.
- [x] P0.5 Notifications + scheduler. AC : preuves automatiques, identité technique vérifiée et confirmation humaine des notifications ; actions riches reportées conformément au MVP.
- [x] P0.6 Autostart. AC : lancement à l'ouverture de session confirmé humainement, désactivation/nettoyage vérifiés, absence de lancement à la connexion suivante confirmée humainement.
- [x] P0.7 Gate. AC : fmt/clippy/13 tests/builds debug et release réussis localement et en CI Windows distante ; preuves humaines consignées, Narrateur écarté à la demande de l'utilisateur. Run 47650581150, commit ab2345a.

État au 2026-12-06 : **phase 0 validée**, P0.1 à P0.7 cochés. Phase 1 en cours : fondations T1.1–T1.3 validées localement ; T1.4 attend la recette humaine du nouveau shell, T1.5 la vérification de la CI adaptée. Narrateur reste écarté à la demande de l'utilisateur. Preuves dans [VALIDATION.md](VALIDATION.md), recette produit dans [PHASE-1.md](PHASE-1.md).

Avancement indépendant de la gate :

- [x] Analyser le XML des treize maquettes et consigner leur correspondance fonctionnelle dans `docs/design/IMPLEMENTATION_NOTES.md`.
- [x] Inscrire les références visuelles et règles de validation dans AGENTS.md.
- [x] P0.2 partiel : palettes POC centralisées, contrastes testés, choix clair/sombre/système, événements clavier natifs, Tokio succès/erreur et dix cycles de fenêtre automatisés. Reste observation humaine, DPI réels et Narrateur.
- [x] P0.5 partiel : scheduler POC extrait, tests d'échéance/rattrapage/déduplication/retry/erreur DB et arrêt avec notifier substitué ; campagne de toast réel distincte ci-dessous.
- [x] P0.4 partiel : rejet d'un client IPC malformé/silencieux testé ; l'IPC redevient disponible après timeout.
- [x] P0.4 complément : récupération après arrêt brutal du processus synthétique (`poc/Smoke-Windows.ps1 -CrashFirst`), persistance SQLite et nouveau double lancement exécutés avec succès.
- [x] P0.5 préparation installée : Inno Setup 6.7.4 installé après autorisation ; installateur POC compilé puis POC installé après une seconde autorisation ; AppUserModelID du raccourci vérifié.
- [x] P0.5 partiel installé : vrai appel WinRT accepté sans fenêtre, ligne de livraison persistée et rattrapage après arrêt/reprise sur la même échéance exécutés.
- [x] P0.5 retour humain : réception visuelle d'un toast confirmée par l'utilisateur le 2026-12-06 ; libellé exact de l'identité affichée non précisé.
- [x] P0.6 partiel réel : autorisation reçue ; `poc/Verify-Autostart.ps1` valide activation REG_SZ/commande quotée, lecture, désactivation et nettoyage. État final désactivé.
- [x] P0.6 session positive : lancement à l'ouverture de session confirmé par l'utilisateur (« il s'est lancé »). Valeur du POC ensuite vérifiée et supprimée ; statut None, autostart désactivé.
- [x] P0.6 session négative : absence de lancement à la connexion après désactivation confirmée par l'utilisateur (« il ne s'est pas démarré »). Recette autostart clôturée, état désactivé conservé.
- [x] P0.5 recette humaine : notifications confirmées fonctionnelles après présentation des scénarios restants ; retour global, sans transcription du nom affiché ni traces détaillées par scénario. Identité technique vérifiée séparément.
- [x] Campagne complémentaire : délai de rappel configurable pour recette de veille, pilote de session manuelle isolée, fmt/Clippy/13 tests/debug/release et nouveaux pilotes natifs UI/crash réussis. Aucune recette humaine A–D déduite de ces contrôles ; voir POC-WINDOWS.md.
- [x] Retour humain complémentaire : raccourcis/navigation clavier, thème et fonctionnement courant du tray confirmés. Les scénarios particuliers DPI, Narrateur, Tokio manuel, Explorer et arrêt de session restent à préciser/tester ; P0.2/P0.4 non clôturés.
- [x] Retour humain suivant : Tokio succès/erreur, incrémentation pendant l'attente et redimensionnement confirmés. Narrateur non exécuté, écarté explicitement à la demande de l'utilisateur ; aucune conformité revendiquée. DPI 125/150 %, Explorer et arrêt de session restent ouverts.
- [x] Dernier retour humain : « le cycle de vie fonctionne, le DPI aussi, les notifications aussi ». Confirmation des catégories de recette restantes ; ne pas inventer de relevés par scénario. Seule la CI distante reste à exécuter pour P0.7.

## Phase 1 — Fondations (P1)
- [x] T1.1 Stabiliser crates et ports, isoler POC des données de production. AC : graphe vérifié, binaires et bases distincts, namespaces et sous-dossiers protégés, compilation et test de refus sans mutation réussis.
- [x] T1.2 Créer migrations modèle métier, indexes, seed catégories/paramètres idempotent. AC : quinze tables MVP, index/FK/contraintes, DB vide et montée v1 vers v2, réouverture sans écraser les préférences et intégrité testées.
- [x] T1.3 Repositories, transactions, DTO, erreurs, validation, horloge injectable. AC : ports et adaptateurs de fondation, valeurs métier typées, transaction candidature/historique et rollback après erreur, tests sur DB temporaire avec horloge fixe. Les CRUD complets restent dans les phases métier.
- [x] T1.4 Shell GPUI navigation, layout, thème, composants formulaires/tableaux, états vides. Navigation/focus/thèmes/F5/redimensionnement/DPI et corrections d'alignement confirmés humainement. Voir PHASE-1.md.
- [ ] T1.5 GitHub Actions windows-latest. Toolchain et actions épinglés, cache préparé, check/fmt à chaque push ; Clippy/suite complète en fin de phase et release à la livraison par workflow_dispatch, selon la nouvelle stratégie. AC : pipeline reproductible, sans données personnelles ; nouvelle configuration distante encore non exécutée.

## Phase 2 — Candidatures (P1)
- [ ] T2.1 CRUD entreprise/catégorie et sélecteurs de formulaire. AC : pas de suppression référencée, doublons signalés.
- [ ] T2.2 CRUD candidature et validation des champs. AC : champs spécifiés conservés après redémarrage, date obligatoire dès envoi, erreur URL claire.
- [ ] T2.3 Liste, recherche, filtres combinés, tri, fiche détaillée. AC : résultats corrects et états vide/erreur.
- [ ] T2.4 Statut, historique et archivage/restauration. AC : transaction, historique exact, correction possible, terminal traité.

## Phase 3 — Contacts et entretiens (P1)
- [ ] T3.1 CRUD contacts, recherche et association N:M. AC : même contact lié à deux offres, retrait association non destructif.
- [ ] T3.2 Entretiens multiples et interactions. AC : création/report/annulation, fuseau, historique préservé.
- [ ] T3.3 Vue prochaines échéances et timeline. AC : tri et exclusion annulés, dernière interaction dérivée.

## Phase 4 — CV (P1)
- [ ] T4.1 Import atomique de fichiers, métadonnées, bibliothèque. AC : erreurs fichier absent/invalide, aucune traversée chemin.
- [ ] T4.2 Versionnement, choix du CV exact, défaut catégorie. AC : une version v1 liée reste identique après v2 ; suppression référencée refusée.
- [ ] T4.3 Ouvrir copie externe, exporter, archiver. AC : version historique préservée, cancel sélecteur sans erreur.

## Phase 5 — Rappels et Windows (P1)
- [ ] T5.1 Règles paramétrables, génération/annulation transactionnelles. AC : tests horloge fixe sur J+7, réponse, terminal, entretien reporté.
- [ ] T5.2 Scheduler durable, leases, retry, snooze, rattrapage et déduplication. AC : tests redémarrage, concurrence, crash simulé, DST, rappels dus.
- [ ] T5.3 UI rappels + toast réel. AC : traiter/reporter/annuler ; notification quand fenêtre masquée ; si OS bloque toast rappel reste visible.
- [ ] T5.4 Intégrer tray, CLI, instance unique, autostart opt-in. AC : refaire checklist P0 sur produit.

## Phase 6 — Templates (P1)
- [ ] T6.1 CRUD, seed et profil utilisateur. AC : modèles modifiables, persistants et duplicables.
- [ ] T6.2 Rendu strict des variables et aperçu. AC : tests substitutions, inconnues, valeurs absentes, accents, entrées malicieuses.
- [ ] T6.3 Copier / mailto, enregistrer relance manuellement. AC : encodage, aucun envoi automatique, copier ne modifie pas historique.

## Phase 7 — Livraison MVP (P1)
- [ ] T7.1 Dashboard indicateurs de base et rappels. AC : calculs sur fixtures, zéro dénominateur géré.
- [ ] T7.2 Export CSV, backup ZIP et restauration. AC : roundtrip DB+CV, backup corrompu refusé, rollback, zip slip, WAL.
- [ ] T7.3 Paramètres, logs rotatifs sans données sensibles, doc utilisateur. AC : préférences persistantes et erreurs compréhensibles.
- [ ] T7.4 Installateur Inno Setup, version et ressources. AC : installation/désinstallation sur Windows propre, données conservées, auto-start nettoyé, notification testée avec identité installée.
- [ ] T7.5 Recette complète, CI, build release. AC : scénario créer candidature -> lier contact/CV -> entretien -> relance -> toast -> mail -> sauvegarde/restauration, puis redémarrage ; aucune régression critique.

## Phase 8 — Version 1.0 améliorée (P2)
- [ ] T8.1 Kanban drag/drop, historique transactionnel.
- [ ] T8.2 Statistiques avancées et filtres période, graphiques et comparaison versions CV.
- [ ] T8.3 Calendrier avancé, aperçu PDF si bibliothèque compatible et sûre.
- [ ] T8.4 Actions toast riches et deep links si POC valide, tests activation installée/instance unique.
- [ ] T8.5 Import CSV avec aperçu, FTS5, pièces jointes, internationalisation EN.

## Phase 9 — Évolutions (P3, nouvelle décision requise)
- [ ] Étudier intégrations mail/calendrier OAuth, capture URL, extension navigateur, LLM local, synchronisation. Ne pas implémenter sans spécification et autorisation.

## Recette minimale manuelle Windows
- [ ] Lancer application installée, créer candidature, filtrer, changer statut et retrouver historique.
- [ ] Lier contact et deux entretiens, reporter l'un, vérifier échéances.
- [ ] Importer CV v1, lier à offre, importer v2, exporter v1 et comparer hash.
- [ ] Fermer fenêtre ; recevoir rappel test, ouvrir tray, reporter/traiter.
- [ ] Simuler arrêt puis reprise ; rattraper rappel sans multiplication incontrôlée.
- [ ] Générer mail, vérifier variables, copier, marquer relance explicitement.
- [ ] Exporter backup, restaurer sur dossier isolé, vérifier fichiers et DB.
- [ ] Tester double lancement, DPI 125/150 %, thème, clavier, session autostart opt-in, désinstallation.
