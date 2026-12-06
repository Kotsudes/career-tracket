# Design system — Career Tracker

Référence normative pour l'agent GPUI. Reproduire les SVG en composants natifs, ne pas afficher les SVG comme interface interactive. Les exemples sont fictifs. Les dimensions sont en pixels logiques (DIP), à adapter au DPI Windows.

## Identité et tokens

| Token | Sombre | Clair proposé |
|---|---|---|
| background | #14171D | #F5F7FA |
| sidebar | #1B1F27 | #E9EDF3 |
| surface | #20252F | #FFFFFF |
| surface-raised | #252B36 | #F0F3F8 |
| border | #323946 | #D1D8E3 |
| text-primary | #E5E7EB | #202938 |
| text-secondary | #9DA8BA | #526176 |
| primary | #4879D7 | #315FBD |
| selection | #303E58 | #DCE7FC |
| selection-text | #C3D7FF | #244C9A |
| focus | #93B7FF | #315FBD |

Le thème sombre est la référence visuelle initiale. Le thème clair est une proposition à implémenter et vérifier séparément. Vérifier les contrastes WCAG AA des textes et composants ; ajuster les couleurs si nécessaire (notamment texte blanc sur bouton primaire).

| Statut | Fond sombre | Texte sombre |
|---|---|---|
| Envoyée / neutre | #323B47 | #A8B7C8 |
| En attente | #453922 | #EAC477 |
| Entretien | #263C60 | #93B7FF |
| À relancer / refusée | #492E35 | #F3A5A5 |
| Acceptée / succès | #193D30 | #83D5AD |

À relancer est un indicateur calculé, non un statut métier. Ne jamais utiliser uniquement la couleur pour transmettre un état. En clair, employer des fonds pâles et du texte foncé correspondant ; vérifier les contrastes.

## Typographie et géométrie

- Segoe UI, repli police système ; corps 14 DIP, métadonnées 12–13, titre de page 25/32 semi-gras, titre de section 17/24, KPI 30–34.
- Grille d'espacement : 4, 8, 12, 16, 20, 24, 32. Rayon standard 6, cartes 6–8, badges 4–6.
- Fenêtre de référence : 1200 × 760 ; minimum proposé 900 × 600. Barre de titre 36, sidebar 220, marge principale 26, marge droite 26, gap 8–16.
- Bouton et champ : 36 de haut minimum ; ligne tableau 48, en-tête 42 ; navigation 38 avec pas 45.
- Employer des icônes vectorielles cohérentes (16–20 DIP) issues du kit ou d'une bibliothèque compatible ; les glyphes des SVG ne sont que des marqueurs. Pas d'emoji comme icônes finales.
- Utiliser la décoration native Windows si la barre de titre personnalisée ne permet pas de conserver Snap Layouts, déplacement et accessibilité.

## Composants communs

AppShell, Sidebar, PageHeader, Button (primaire, secondaire, destructif, icon-only), Input, TextArea, Select, DatePicker, StatusBadge, DataTable, FilterBar, EmptyState, ErrorState, Skeleton, Modal, Toast, ConfirmDialog, FilePicker, Timeline, StatCard, KanbanCard.

États : default, hover, pressed, focus visible (anneau 2 DIP), disabled, loading, invalid. Le focus ne doit pas être caché. Les erreurs sont affichées près du champ et dans un résumé si plusieurs champs échouent. Un bouton en cours de sauvegarde désactive les doubles soumissions. Les actions destructives exigent confirmation ; l'archivage est privilégié.

## Adaptation et accessibilité

À largeur réduite, sidebar compacte ~64 DIP, libellés accessibles et tooltips ; cartes KPI en 2 colonnes ; formulaires à une colonne ; panneaux latéraux empilés ; tableaux défilables horizontalement avec colonne principale visible. Scroll vertical du contenu, pas de défilement global de la navigation. Tester 900×600, 1200×760, 1920×1080, DPI 100/125/150/200 %. Respecter le thème système si sélectionné. Navigation Tab/Shift+Tab, Enter, Escape ; focus initial logique et restauré après fermeture des dialogues. Prévoir noms accessibles via API disponibles et noter toute limitation GPUI.

## Raccourcis proposés

Ctrl+N nouvelle candidature (sauf saisie bloquante), Ctrl+F recherche de la vue, Ctrl+S enregistrer formulaire/template, Escape fermer dialogue, F5 actualiser. Aucun raccourci global Windows requis.
