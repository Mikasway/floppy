# pixel-lot3 : ligne choisie et colonnes des menus

Base 3dc5f0f3. Brief : tâche Orca task_8cc59e7e283d (plan validé par le propriétaire, lot 3 de art-work/revue-pixel/RAPPORT.md).

## Tâches
- [ ] Tests rouges : `slot-ui/tests/menu_fit.rs` (toutes les pages, 640 et 720, fr et en, deux styles), légendes, titre
- [ ] Style pixel : ligne choisie et curseur dans l'or de la coche, curseur en carrés de 2 px haut comme la lettre
- [ ] Colonnes : une page centrée dont une ligne ne tient pas part toute à gauche ; six lignes au plus, défilement existant
- [ ] Contraste : voile du décor des menus de 0,65 à 0,80 en style pixel
- [ ] Style normal : 0 recouvrement libellé/valeur
- [ ] Liaison : MODE avant son bouton ; horloge en anglais : OK pour la date comme pour la ville ; titre du jeu lisible sur fond clair
- [ ] Rendus avant/après, mesures, RAPPORT.md
- [ ] Relectures opus (code, sécurité, design), 2 tours au plus
- [ ] Suites complètes slot-ui et slot, clippy, PR, CI verte

## Hors périmètre
Autres ors, police des titres, en-têtes de série, anciens boutons, cadre commun, icônes lissées, mots du pied fixés au lot 2, `slot_plugged*`.

## Décisions
- 2026-12-23 l'or est `check_gold` : clair sur la première rangée, ombre sur la dernière, `CHECK_INK` entre les deux. Aucune couleur créée.
- 2026-12-23 voile à 0,80, la valeur déjà posée sur un jeu en cours : le gris des lignes garde 4,5 même sur un fond blanc. Style pixel seulement, le défaut 18 est classé là.
- 2026-12-23 six lignes au plus sur toutes les pages, dans les deux styles : même fenêtre et même barre de défilement que Système.
