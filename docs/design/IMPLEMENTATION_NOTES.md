# Analyse des références et ordre d'implémentation

Analyse XML des treize fichiers effectuée le 2026-12-06. Cette analyse ne constitue ni une implémentation des pages ni une comparaison visuelle de fenêtres rendues. Les originaux ne sont pas modifiés. Les dépendances de ROADMAP restent applicables : le shell produit et ses écrans attendent la gate phase 0.

## Structure commune

Les treize SVG ont un viewBox `0 0 1200 760`. Les douze écrans applicatifs partagent la décoration illustrée de 36 DIP, la sidebar 220 DIP, les lignes de navigation de 38 DIP à pas de 45, un contenu débutant à x=246 et une limite droite à x=1174. Le fond `#14171D`, les surfaces `#20252F`, la sélection `#303E58`, le texte `#E5E7EB`, les champs de 36 DIP et les rayons de 6 DIP constituent la base commune. Le treizième, system-tray.svg, est une illustration du rendu système, sans shell produit.

Le code doit exprimer ces rapports avec des régions flexibles et des tokens, jamais avec une transposition des coordonnées absolues. La décoration native reste prioritaire pour Snap Layouts. Les glyphes Unicode du dessin ne sont pas un catalogue d'icônes à recopier.

## Correspondance des treize écrans

| Référence | Composition analysée | Contrat à préserver / phase autorisée |
|---|---|---|
| dashboard.svg | Quatre KPI de 226 × 102, tableau récent, recherche/filtre, prochain rappel | Chiffres dérivés de SQLite ; aucune valeur fictive initialisée. Phase 7 pour le dashboard métier. |
| applications.svg | Tableau/Kanban, recherche, catégorie, statut, filtres avancés, pagination | Tri stable et filtres combinés ; « À relancer » reste un indicateur séparé du statut. Phase 2 ; Kanban après MVP. |
| application-form.svg | Surface de 928 DIP, deux colonnes de 432 DIP, footer Annuler/Enregistrer | Intitulé/entreprise/catégorie obligatoires ; date requise dès envoi. Les astérisques pays/contrat de l'illustration n'ajoutent pas de contrainte métier absente de SPECIFICATION. L'entretien crée un événement séparé. Phase 2. |
| application-details.svg | Titre/statut/actions, informations et contacts en deux panneaux, historique et échéances | Préserver CV exact et relations multiples ; les onglets exigés par SPECIFICATION priment sur l'absence d'onglets dessinés. Phases 2 puis 3/4/5. |
| kanban.svg | Quatre colonnes illustrées, cartes et menus | Exposer les huit statuts métier ; « Clôturée » ne devient pas un statut supplémentaire. Alternative clavier au drag/drop. Phase 8. |
| contacts.svg | Recherche, tableau, fiche sélectionnée | Association N:M ; coordonnées fictives du dessin jamais importées dans la DB produit. Phase 3. |
| interviews.svg | Calendrier 590 DIP et panneau À venir | Liste native avant calendrier avancé ; fuseau et plusieurs événements conservés. Phases 3 et 8. |
| reminders.svg | Trois onglets, lignes avec Ouvrir/Reporter/Terminer | Statut métier séparé de la livraison, dates locales, rappels annulés accessibles. Phase 5 ; seul rappel POC isolé autorisé avant gate. |
| resumes.svg | Grille bibliothèque, document/version/langue/usages et trois actions | Ouvrir une copie de travail ; version envoyée immuable. Phase 4. |
| email-templates.svg | Liste 245 DIP, éditeur 669 DIP, objet/corps/variables, aperçu/copie | Toutes les variables autorisées dans SPECIFICATION, validation stricte, aucune action d'envoi. Phase 6. |
| statistics.svg | Quatre KPI, catégories et histogramme hebdomadaire | Périodes et dénominateurs explicites, absence de données représentée ; valeurs du SVG sans valeur de test métier. Phases 7 et 8. |
| settings.svg | Onglets Apparence/Windows/Rappels/Données | Clair/sombre/système ; l'autostart dessiné « Activé » est un exemple, jamais la valeur initiale. Phases 1/5/7 après gate ; choix d'apparence testé sur POC en phase 0. |
| system-tray.svg | Menu système 320 × 344, toast et deux actions | Windows contrôle l'apparence. Toast simple bloquant phase 0 ; actions riches et clic d'activation restent reportables selon PHASE-0, malgré leur présence illustrée. |

## Adaptations justifiées pour le POC

Le compteur et les sondes runtime de P0.2 restent un outil de validation distinct ; aucun SVG métier ne représente cet écran. Pas de dashboard factice ni d'enregistrement de candidature par le menu POC. Le POC vérifie les palettes avec des composants GPUI Kit, la police Segoe UI et les choix clair/sombre/système. Son minimum de 540 × 560 et sa disposition simplifiée ne prétendent pas reproduire le shell 1200 × 760 ou le minimum produit 900 × 600. Ces contraintes produit seront traitées à T1.4 après gate.

L'accent sombre `#4879D7` avec texte blanc ne donne que 4,21:1. Le token primaire POC est ajusté à `#3F6CC4` (5,06:1), comme le permet DESIGN_SYSTEM pour WCAG AA. Le clair conserve `#315FBD` (6,00:1). Les tests mathématiques couvrent les paires de texte utilisées ; ils ne prouvent pas le contraste de tout composant, l'anticrénelage ou le rendu réel.

Les palettes restent dans `crates/desktop/src/poc/theme.rs` pendant la gate. Leur réutilisation éventuelle dans le thème produit devra faire partie de T1.4, avec les composants et métriques complets. La sélection du thème est aussi nommée dans un texte « Thème : Clair/Sombre/Système » : l'état selected du bouton ne suffit pas à lui seul à établir son annonce par un lecteur d'écran.
