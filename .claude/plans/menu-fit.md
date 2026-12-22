# Défauts visibles des menus  (classe: borné)
But: libellé « Marquer comme terminé (X maintenu) » entier, START à la marge des autres boutons, rangée Visibilité à la taille des autres rangées de légendes.
Base: origin/console-build (5f4184ce)   Branche: claude/menu-fit-9a9e
Vérif: cargo test -p slot-ui (complet) + cargo clippy --workspace --all-targets
Hors périmètre: page Commandes sans bouche, forme de la barre, PPSSPP, card/System, CI, BaseOS, anciens buttonlegend_*.png. Merge interdit.

## Tâches
- [x] 1. Test rouge puis correctif : libellé de page entier dans les marges (quick_label_face)
- [x] 2. Test rouge puis correctif : marge de bord de START (bitmaps.rs PAD)
- [x] 3. Rangée Visibilité : test rouge (crates/slot/tests/visibility.rs) puis retour à la ligne à taille normale
- [ ] 4. Rendus avant/après et mesures.txt dans art-work/menu-fit/
- [ ] 5. slot-ui complet, clippy workspace
- [ ] 6. Relectures reviewer + security-reviewer + design-reviewer (2 rounds max)
- [ ] 7. PR vers console-build, CI

## Décisions / rulings
- 2026-12-22 Défaut 1 : la mise en page coupait au mot, sans rétrécir, à 720 px de large. Le libellé passe à la taille qui tient dans 555 px (640 moins les marges), plancher MENU_MIN_PX existant. Même cause, même correctif pour « Revenir aux réglages de la console ».
- 2026-12-22 Défaut 3 : cause = draw_spread_legends_each réduit toute la rangée quand la somme des légendes dépasse l'écran (échelle 0,55 à 0,75 en français).
- 2026-12-22 Défaut 3, choix B (retour à la ligne) pris par le worker : question posée par ask, coordinateur arrêté sans répondre, consigne reçue de trancher. Les légendes qui ne tiennent pas passent sur une seconde ligne, sur le même fond que la barre. Écarté : « la dernière légende disparaît » (choix 3 (a) du handoff), qui cachait Y et START à 640. Si c'est faux : retirer draw_legends_above et ne dessiner que les légendes de la barre.
- 2026-12-22 Conséquence : le titre du jeu, dessiné au même endroit, est couvert tant que Visibilité est ouverte.
