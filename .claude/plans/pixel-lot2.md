# pixel-lot2 — pied de page fin (revue pixel du 23/12)

Base : console-build f69cca2e. Branche : claude/pixel-lot2-7c4e. Lot dispatché par l'orchestrateur.
Objectif : une seule empreinte de barre sur tous les écrans à pied de page, en 640×480 et 720×480, français et anglais, styles pixel et normal.

## Tâches
- [x] 1. Test rouge : légende de 12 px, marge, air avec la fente, fente dessinée, encre du thème, sur chaque écran à pied de page (tests/nothing_overflows.rs).
- [x] 2. Style pixel : légendes de 12 px à l'échelle entière, capitales centrées sur le bouton.
- [x] 3. Une seule marge (14 px) et un seul placement : deux légendes au plus par côté, aucune échelle.
- [x] 4. Fente dessinée partout : raccourcis, commandes, horloge, sélection, visibilité, choix du cœur, couleur perso, questions plein écran.
- [x] 5. Mots courts, français et anglais.
- [x] 6. Thème clair : claviers, mise à jour, questions.
- [x] 7. Rendus et mesures dans art-work/pixel-lot2/.
- [x] 8. Suites complètes, clippy, relectures, PR vers console-build.

## Décisions
- 2026-12-23 marge de 14 px partout, dans les deux styles : tout tient. Il reste 177 px par côté en 640 (bord 14, fente à 194, air 3).
- 2026-12-23 au plus deux légendes par côté, écartées de 16 px (pixel) ou 10 px (normal).
- 2026-12-23 style normal : taille de légende inchangée (16 px), ce sont les mots qui raccourcissent.
- 2026-12-23 Visibilité : le bouton START mesure 86 px, il ne tient avec aucune autre légende du même côté. « ÉTAGÈRE [START] » passe en haut à droite, il cache l'étagère entière. Aucune touche ne change.
- 2026-12-23 cette légende attend que les mots dits en haut (« VISIBILITÉ », « ÉTAGÈRE MASQUÉE ») s'effacent, 1,5 s : le bandeau la grisait et les messages longs la recouvraient.
- 2026-12-23 la barre de Visibilité dit MASQUER, ou MONTRER quand seuls des jeux masqués sont cochés. Dans Favoris, sans étagère à masquer, MONTRER monte en haut à droite quand les deux servent. X et Y marchent toujours tous les deux. Sur une série, MASQUER seul quand un jeu masqué et un jeu visible sont cochés : choix du pilote, la règle des étagères de console (la base y disait aussi MONTRER).
- 2026-12-23 mots courts : VIDER, LIER, DÉFAUT, FIN, CHOIX, ÔTER, VISIBLE, PUCE, OK, +/- ; RESET, BACK, PICK, DROP, VISIBLE, CORE, OK, +/-. COCHER et CŒUR ne laissaient pas 3 px d'air dans le style normal.
- 2026-12-23 questions et messages plein écran (mode enfant, réparation, oubli, réinitialisation, suppression, mise à jour, hors ligne) : ils n'avaient pas de barre du tout, ils ont la même que les autres.
- 2026-12-23 écrans de liaison : la prise du câble garde la place de la fente. Même marge, même taille.
- 2026-12-23 slot_plugged et slot_plugged_pixel (barre sombre fermée) ne servent plus qu'aux tests ; laissés, la version claire sert de corps à l'imprimante.
- 2026-12-23 review r1 : render_studio.rs (Linux et macOS) mesurait des légendes étalées, il mesure les deux côtés de la fente ; plaque sombre sous la légende du haut, lisible sur un fond clair ; MONTRER rendu à Favoris ; réseaux, oubli, collections et offre de mise à jour ajoutés au test ; traduction « Select » retirée ; la finition « Clear » de la coque a son propre mot, « Transparent ».
- 2026-12-23 non mesurés par le test, vus en rendu seulement : la réparation de la carte. L'association RomM n'est ni l'un ni l'autre (option romm).
- 2026-12-23 review r2 : MONTRER en haut recouvrait le nom d'une série (majeur) et la plaque clignotait après chaque message (mineur). Corrigés, test rouge puis vert (series_header.rs).
- 2026-12-23 relecture ciblée du pilote : la plaque de l'écran et celle des messages s'additionnaient (0,72 puis 0,92). Ensemble, elles restent à 0,72 avant, pendant et après un message ou le volume (`Hud::plate_under`), test à l'appui.
