# Références graphiques

Ouvrir les SVG dans un navigateur ou utiliser leur source XML. Le dossier contient treize écrans vectoriels à 1200 × 760 DIP, DESIGN_SYSTEM.md (tokens et composants) et UI_SPECIFICATION.md (interactions et critères). Le tableau de bord reprend la maquette sombre initiale, redimensionnée ; les autres écrans sont des déclinaisons nouvelles. Le menu tray est une illustration et non une exigence de rendu exact Windows.

L'[analyse d'implémentation](IMPLEMENTATION_NOTES.md) consigne les treize compositions, leur correspondance avec les phases, les écarts fonctionnels à éviter et l'ajustement de contraste du POC. Les règles ci-dessous sont désormais intégrées à AGENTS.md.

Ajouter à AGENTS.md :

> Pour toute tâche UI, lire docs/design/DESIGN_SYSTEM.md et docs/design/UI_SPECIFICATION.md, puis le SVG de référence dans docs/design/mockups/. Implémenter l'interface en composants GPUI natifs. Respecter les tokens, la hiérarchie et la densité ; documenter les écarts. Sans node_repl, poursuivre le développement et consigner les vérifications graphiques manuelles dans docs/VALIDATION.md.
