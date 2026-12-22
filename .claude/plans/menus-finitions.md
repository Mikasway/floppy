# menus-finitions (base c5ed3ecf)
But: quatre défauts visibles des menus, une PR vers console-build. Merge par l'orchestrateur.
Hors lot: tout le reste des menus.

- [x] 1. SELECT maintenu sur une carte sans jeu : plus de plantage (test rouge d'abord)
- [x] 2. « Terminé (X maintenu) » à la taille de ses voisins, test de largeur
- [x] 3. Glyphe « · » dans les polices pixel, test sur tous les textes français et anglais
- [x] 4. Accent du « À » pixel rapproché, rendu zoomé
- [ ] Rendus avant/après, mesures, relectures, PR

## Décisions
- 2026-12-22 libellé « Terminé (X maintenu) » / « Finished (Hold X) » — le plus court, un nom comme « Favori » à côté. Coût si faux : un texte.
- 2026-12-22 « · » ajouté aux trois polices plutôt qu'un autre séparateur — le style normal garde le même texte. Coût si faux : trois glyphes.
- 2026-12-22 À : la mesure dit 1 rangée libre comme É/È ; accent posé sur la lettre dans toutes les polices pixel (T3 seul d’abord, étendu à T2 et S2 après relecture : « À L’INSTANT »). Coût si faux : une ligne.
- 2026-12-22 plantage corrigé dans `Shelf::row` (pas dans draw_picking) — l'étagère vide n'interroge plus personne sur sa cartouche de devant.
- 2026-12-22 round 1 : sécurité PASS ; code 2 mineurs (À en T2/S2, test trop permissif) ; design 1 mineur (« Sélectionner » non grisé sur carte vide) ; tous corrigés.
