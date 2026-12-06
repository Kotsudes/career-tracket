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

État au 2026-12-06 : **phases 0 et 1 validées**. Shell et corrections confirmés humainement, contrôles complets locaux réussis et CI check/fmt/cache réussie sur 5026b37. T2.1 et T2.2 validées après recette et correction du message de suppression ; reprise à T2.3. Narrateur reste écarté à la demande de l'utilisateur. Preuves dans [VALIDATION.md](VALIDATION.md), recette produit dans [PHASE-1.md](PHASE-1.md).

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
- [x] T1.5 GitHub Actions windows-latest. Toolchain/actions épinglés et CI check/fmt/cache réussie (run 47671869982). Clippy/suite complète en fin de phase et release à la livraison via workflow_dispatch ; étapes distantes non sélectionnées marquées skipped, pas réussies. Contrôles complets de phase 1 réussis localement.

## Phase 2 — Candidatures (P1)

T2.3, T2.4, format JJ/MM/AAAA, T3.1, T3.2 et T3.3 validés (recette humaine + scénario piloté) sur la session isolée t23-manual ; voir VALIDATION.md. T4.1, T4.2 et T4.3 validés humainement sur la session isolée t23-manual. T5.1 et T5.2 validés (T5.1 humainement, T5.2 par tests AC). Prochaine tâche : T5.3.

- [x] T2.1 CRUD entreprise/catégorie et sélecteurs de formulaire. Recette humaine confirmée ; message de suppression référencée corrigé et régression SQLite testée. Doublons signalés, archivage/restauration et sélecteurs fonctionnels. Voir VALIDATION.md.
- [x] T2.2 CRUD candidature et validation des champs. Recette native confirmée ; persistance/réouverture, transaction et CV exact existant testés automatiquement. Choix d'un nouveau CV à brancher avec T4.2. Date obligatoire dès envoi, erreur URL claire. Voir VALIDATION.md pour la portée de la recette et les devises proposées.
- [x] T2.3 Liste, recherche, filtres combinés, tri, fiche détaillée. Recherche entreprise/poste normalisée, filtres catégorie/statut/contrat/pays/plage de dates combinés, tri utilisateur stable par en-tête, pagination 25 lignes avec total, fiche détaillée (informations complètes, retour liste, édition). Tests unitaires application + test SQLite dédié réussis ; recette humaine « ça fonctionne » reçue. AC : résultats corrects et états vide/erreur.
- [x] T2.4 Statut, historique et archivage/restauration. `ApplicationStatus::is_terminal` (accepted/rejected/withdrawn), compteur « actives », bascule « Afficher les archivées », archiver/restaurer par ligne et depuis la fiche (UPDATE atomique, indépendant du statut), carte « Historique » dans la fiche. Tests domaine/sélection/SQLite réussis ; recette humaine confirmée (« bon fonctionnement »). AC : transaction, historique exact, correction possible, terminal traité.

## Phase 3 — Contacts et entretiens (P1)
- [x] T3.1 CRUD contacts, recherche et association N:M. Domaine `Contact` (validation nom/e-mail/LinkedIn), CRUD transactionnel SQLite, recherche normalisée, archivage, doublon non bloquant, liste Contacts + formulaire, carte Contacts dans la fiche (associer/retirer). Tests domaine/application/infrastructure réussis ; recette humaine « C'est bon ». AC : même contact lié à deux offres, retrait association non destructif.
- [x] T3.2 Entretiens multiples et interactions. AC : création/report/annulation, fuseau, historique préservé. Tests domaine/application/infrastructure réussis ; recette humaine « ça fonctionne » (ajout/report/terminer/annuler + événements dans l'historique). Voir VALIDATION.md.
- [x] T3.3 Vue prochaines échéances et timeline. AC : tri et exclusion annulés, dernière interaction dérivée. Test infrastructure + scénario piloté `--verify-interviews` (PASS) et recette humaine confirmée (alignement corrigé) ; voir VALIDATION.md.

## Phase 4 — CV (P1)
- [x] T4.1 Import atomique de fichiers, métadonnées, bibliothèque. AC : erreurs fichier absent/invalide, aucune traversée chemin. Test infrastructure (import atomique, absent/invalide/traversée, cleanup) + scénario `--verify-resumes` PASS + recette humaine « ça fonctionne ». Voir VALIDATION.md.
- [x] T4.2 Versionnement, choix du CV exact, défaut catégorie. AC : une version v1 liée reste identique après v2 ; suppression référencée refusée. Test infrastructure (v1 liée inchangée après v2, suppression référencée refusée) + recette humaine « ça fonctionne ». Voir VALIDATION.md.
- [x] T4.3 Ouvrir copie externe, exporter, archiver. AC : version historique préservée, cancel sélecteur sans erreur. Test infrastructure (export sans toucher la version stockée, anti-écrasement, anti-traversée) + recette humaine « ça fonctionne » (copie externe, export, annulation sélecteur sans erreur). Voir VALIDATION.md.

## Phase 5 — Rappels et Windows (P1)
- [x] T5.1 Règles paramétrables, génération/annulation transactionnelles. AC : tests horloge fixe sur J+7, réponse, terminal, entretien reporté. Test infrastructure PASS + onglet « Rappels » validé humainement (« je confirme ») ; voir VALIDATION.md.
- [x] T5.2 Scheduler durable, leases, retry, snooze, rattrapage et déduplication. AC : tests redémarrage, concurrence, crash simulé, DST, rappels dus — 4 tests scheduler PASS (infrastructure 33) ; voir VALIDATION.md.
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
