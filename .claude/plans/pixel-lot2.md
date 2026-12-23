# pixel-lot2 — pied de page fin (revue pixel du 23/12)

Base : console-build f69cca2e. Branche : claude/pixel-lot2-7c4e. Lot dispatché par l'orchestrateur.
Objectif : une seule empreinte de barre sur tous les écrans à pied de page, en 640×480 et 720×480, français et anglais, styles pixel et normal.

## Tâches
- [ ] 1. Test rouge : légende de 12 px, marge, air avec la fente, fente dessinée, encre du thème, sur chaque écran à pied de page (tests/nothing_overflows.rs).
- [ ] 2. Style pixel : légendes de 12 px à l'échelle entière, capitales centrées sur le bouton.
- [ ] 3. Une seule marge (14 px) et un seul placement : deux légendes au plus par côté, aucune échelle.
- [ ] 4. Fente dessinée partout : raccourcis, commandes, horloge, sélection, visibilité, choix du cœur, couleur perso, questions plein écran.
- [ ] 5. Mots courts, français et anglais.
- [ ] 6. Thème clair : claviers, mise à jour, questions.
- [ ] 7. Rendus et mesures dans art-work/pixel-lot2/.
- [ ] 8. Suites complètes, clippy, relectures, PR vers console-build.

## Décisions
- 2026-12-23 marge de 14 px partout, dans les deux styles : tout tient. Il reste 177 px par côté en 640 (bord 14, fente à 194, air 3).
- 2026-12-23 au plus deux légendes par côté, écartées de 16 px (pixel) ou 10 px (normal).
- 2026-12-23 style normal : taille de légende inchangée (16 px), ce sont les mots qui raccourcissent.
- 2026-12-23 Visibilité : le bouton START mesure 86 px, il ne tient avec aucune autre légende du même côté. « ÉTAGÈRE [START] » passe en haut à droite, il cache l'étagère entière. Aucune touche ne change.
