# Spécification UI — Career Tracker

Lire DESIGN_SYSTEM.md, les SVG correspondants et les spécifications métier avant de coder. Les SVG sont des références statiques, pas des écrans fonctionnels. Les noms d'entreprises servent d'illustrations ; contacts, dates, statistiques et états sont fictifs. Ne pas importer ces exemples dans la base de production.

## Navigation

Sidebar persistante : Tableau de bord, Candidatures, Contacts, Entretiens, Rappels, Mes CV, Templates de mail, Statistiques ; Paramètres en bas. La sélection suit la route active. Les formulaires et fiches sont des sous-vues avec retour. Conserver recherche, filtres et position de défilement lors du retour au tableau. Avertir si modifications non sauvegardées.

## Écrans et critères d'acceptation

| SVG | Structure / interactions | Validation |
|---|---|---|
| dashboard.svg | 4 KPI, candidatures récentes, recherche, filtre, prochain rappel, création rapide. | KPI issus de SQLite, clic sur KPI filtre la liste, rappel ouvre la fiche. |
| applications.svg | Tableau triable, recherche entreprise/poste, catégorie/statut, filtres avancés (pays, contrat, dates, CV), pagination, menu ligne, bascule Kanban. | Filtres combinables, tri stable, édition et archivage, état vide, résultats persistants au retour. |
| application-details.svg | Informations, CV exact, contacts, historique, échéances, lien offre, modification et relance. | Toutes les relations sont consultables ; historique actualisé après changement de statut ; plusieurs entretiens possibles. |
| application-form.svg | Formulaire deux colonnes, entreprise existante ou nouvelle, catégories administrables, CV/version, dates, notes. | Validation en ligne, champs obligatoires visibles, date de candidature requise pour une candidature envoyée ; date entretien crée un événement ; annulation sans mutation. |
| kanban.svg | Colonnes par statut, cartes, drag & drop et menu alternatif accessible. | Transition persistée avec historique et recalcul des rappels ; annuler/revenir sur erreur. Colonnes illustratives : exposer tous les statuts métier, avec scroll horizontal ; À relancer reste un badge calculé. |
| contacts.svg | Liste, recherche, fiche sélectionnée, coordonnées, association à plusieurs candidatures. | CRUD, relation multiple, clic mail/téléphone si disponible, aucun doublon silencieux. |
| interviews.svg | Calendrier mensuel, liste à venir, navigation mois, création/modification, fuseau. | Plusieurs événements par jour, détail au clic, report et annulation, rappels mis à jour. |
| reminders.svg | À traiter, à venir, terminés ; ouvrir, reporter, terminer. | Dates affichées localement, report persistant, pas de notification en double, états ignorés/annulés accessibles. |
| resumes.svg | Bibliothèque, métadonnées, ouvrir/exporter/nouvelle version. | Import PDF/DOCX/ODT, historique des versions, export exact, intégrité des fichiers, aucune modification d'une version envoyée. |
| email-templates.svg | Liste, objet, corps, variables, aperçu/copie et sauvegarde. | CRUD, variables inconnues signalées, aperçu avec contexte sélectionné, copie fiable ; pas d'envoi automatique. |
| statistics.svg | KPI, histogrammes, catégories ; filtres période, pays, contrat et CV à ajouter dans l'implémentation. | Calculs depuis données persistées, dénominateurs explicites, affichage — si données insuffisantes. |
| settings.svg | Thème, langue, autostart, tray, règles, sauvegardes. | Préférences persistées ; affichage du résultat réel de l'intégration Windows ; restauration validée avant remplacement des données. |
| system-tray.svg | Menu système, ouvrir, création, rappels, autostart, paramètres, quitter ; toast Windows. | Instance unique, fermer masque selon réglage, quitter arrête, ouverture depuis notification, report persistant. Apparence réelle contrôlée par Windows. |

## États non représentés dans les SVG

- Chargement : skeleton de la zone concernée, navigation disponible ; aucune opération disque/DB lourde sur le thread UI.
- Liste vide : message contextualisé et action principale ; aucun résultat : proposer de réinitialiser les filtres.
- Erreur de lecture : message compréhensible et bouton Réessayer. Erreur de sauvegarde : conserver la saisie et ne pas annoncer un succès.
- Suppression : dialogue avec nom de l'entité et conséquences ; empêcher la suppression des versions de CV référencées.
- Dates : format français jj/mm/aaaa, heure 24 h ; stocker les instants en UTC, dates civiles sans conversion. Respecter le fuseau d'entretien.
- Statuts : libellés du domaine, historique immuable, badge de relance indépendant. Les maquettes simplifient certaines colonnes et listes ; elles ne limitent pas le modèle métier.
- CV : gestion détaillée des versions, prévisualisation PDF si disponible, édition externe sur une copie de travail puis import d'une nouvelle version.

## Protocole agent

1. Implémenter les tokens et composants partagés avant les pages ; respecter les conventions du skill GPUI installé et les versions effectives.
2. Pour chaque tâche UI, ouvrir le SVG (ou lire son XML) et la présente ligne de spécification ; reproduire hiérarchie, alignements, couleurs, densité, puis brancher les données et actions réelles.
3. Éviter les coordonnées absolues dans le code GPUI : utiliser flex, dimensions minimales/maximales et scroll. Ne pas copier un SVG en tant qu'UI.
4. Ajouter états vides, chargement, erreur, validation, focus, clavier ; tester les transitions et la persistance.
5. Capturer l'écran réel à 1200×760 si outil disponible ; comparer visuellement au SVG. Sans node_repl, continuer avec tests Cargo, puis consigner un test manuel à effectuer (capture et comparaison côte à côte).
6. Documenter les écarts justifiés dans VALIDATION.md. Une limitation native ou d'accessibilité prime sur la fidélité pixel parfaite. Ne jamais déclarer une validation graphique effectuée sans preuve.

## Priorités

MVP : shell, dashboard, tableau et formulaire candidatures, fiche, contacts, entretiens (liste avant calendrier si nécessaire), CV, rappels, templates, paramètres, tray. Kanban, calendrier complet et statistiques avancées suivent la roadmap initiale. Les références ne modifient pas les priorités métier existantes.
