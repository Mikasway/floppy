# Défauts visibles des menus  (classe: borné)
But: libellé « Marquer comme terminé (X maintenu) » entier, START à la marge des autres boutons, rangée Visibilité à la taille des autres rangées de légendes.
Base: origin/console-build (5f4184ce)   Branche: claude/menu-fit-9a9e
Vérif: cargo test -p slot-ui (complet) + cargo clippy --workspace --all-targets
Hors périmètre: page Commandes sans bouche, forme de la barre, PPSSPP, card/System, CI, BaseOS, anciens buttonlegend_*.png. Merge interdit.

## Tâches
- [x] 1. Test rouge puis correctif : libellé de page entier dans les marges (quick_label_face)
- [x] 2. Test rouge puis correctif : marge de bord de START (bitmaps.rs PAD)
- [x] 3. Rangée Visibilité : test rouge (crates/slot/tests/visibility.rs) puis retour à la ligne à taille normale
- [x] 4. Rendus avant/après et mesures.txt dans art-work/menu-fit/
- [x] 5. slot-ui complet, clippy workspace
- [x] 6. Relectures reviewer + security-reviewer + design-reviewer (2 rounds max)
- [ ] 7. PR vers console-build, CI

## Décisions / rulings
- 2026-12-22 Défaut 1 : la mise en page coupait au mot, sans rétrécir, à 720 px de large. Le libellé passe à la taille qui tient dans 555 px (640 moins les marges), plancher MENU_MIN_PX existant. Même cause, même correctif pour « Revenir aux réglages de la console ».
- 2026-12-22 Défaut 3 : cause = draw_spread_legends_each réduit toute la rangée quand la somme des légendes dépasse l'écran (échelle 0,55 à 0,75 en français).
- 2026-12-22 Défaut 3, choix B (retour à la ligne) pris par le worker : question posée par ask, coordinateur arrêté sans répondre, consigne reçue de trancher. Les légendes qui ne tiennent pas passent sur une seconde ligne, sur le même fond que la barre. Écarté : « la dernière légende disparaît » (choix 3 (a) du handoff), qui cachait Y et START à 640. Si c'est faux : retirer draw_legends_above et ne dessiner que les légendes de la barre.
- 2026-12-22 (annulé au round 1) Le titre du jeu était couvert tant que Visibilité est ouverte.
- 2026-12-22 Relectures round 1 : sécurité PASS ; code et design FAIL (la seconde ligne couvrait nom d'étagère, lettre de saut, titre et pied des cartouches Game Boy). Corrigé : ces textes et les cartouches remontent au-dessus de la seconde ligne ; test étendu (Game Boy, Favoris, 1024x768, nom visible).
- 2026-12-22 Le libellé long garde 23 px à 720 aussi (26 px y tiendrait) : les faces de menu sont dessinées une fois, sans connaître l'écran, comme les valeurs (VALUE_MAX_WIDTH). Si c'est faux : passer la largeur du canvas à quick_label_face et redessiner quand elle change.
- 2026-12-22 Round 2 (ecec54a2) : sécurité PASS ; design PASS sur les 48 rendus ; code FAIL pour un seul mineur, la coche « terminé » d'une cartouche Game Boy coupée en haut. Corrigé avec son test (marge haute 22, échelle 0,92), sans troisième tour.

## Tour 2 (décision du propriétaire : une ligne, libellés courts, seule l'action utile affichée)
- [x] Deux lignes et leurs effets retirés (titre, cartouches, Game Boy à 92 %) : l'écran reprend la géométrie de la base.
- [x] Mots propres à la rangée : Fin / Cocher ou Décocher / Masquer ou Montrer / Étagère. Anglais inchangé pour B et A ; Hide, Show, Shelf.
- [x] X et Y gardent leur effet dans tous les cas (tests). Sélection mélangée : Masquer seul sur une étagère de console (709 px demandés pour 583 en 640 pixel), Masquer et Montrer sans START (Favoris).
- [x] Relecture : sécurité PASS, design PASS. Le relecteur demandait de mesurer la rangée à chaque écran ; écarté, la décision fixe le critère à 640 pixel (709 px fr, 611 px en, pour 583). Test du grisage ajouté.
- [ ] Relectures du diff complet, rendus tour2, slot-ui complet, push.
