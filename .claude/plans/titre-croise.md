# titre-croise : le nom de l'étagère s'efface, puis le titre apparaît  (classe: borné)
But: à aucune image le nom de l'étagère (ou la lettre de saut) et le titre du jeu ne sont visibles ensemble.
Base: origin/console-build (f53aeeeb)   Branche: claude/titre-croise-29cc
Vérif: cargo test -p slot + cargo test -p slot-ui (complets, une fois, à la fin)
Hors périmètre: BaseOS, chargeur, CI, web/, card/, README. Merge interdit.

## Tâches
- [x] 1. Test rouge (crates/slot/tests/show_titles.rs)
- [x] 2. Correctif (crates/slot/src/app.rs : durées et title_alpha)
- [x] 3. Planche avant/après dans art-work/titre-croise/
- [x] 4. Relectures reviewer + security-reviewer + design-reviewer (2 rounds max)
- [x] 5. Suites complètes, PR 74 vers console-build, CI

## Décisions
- 2026-12-23 (propriétaire) Les deux textes se succèdent. Durée totale non allongée, nom pas sensiblement moins lisible.
- 2026-12-23 Durées : apparition 200, plein 1400 (était 1200), effacement 400 (était 800), titre 200. Total 2200 ms inchangé. Le nom passe sous la demi-opacité à 1800 ms, comme avant. Coût : le titre est à demi visible à 2100 ms au lieu de 1800.
- 2026-12-23 Test rouge sur la base : les deux textes visibles ensemble de 1405 à 2200 ms (797 ms mesurés à la milliseconde). Vert après.
- 2026-12-23 `the_rack_name_fades_into_the_title_on_a_rack_change` (renommé `…gives_way_to…`) regardait à 1700 ms un titre à demi visible : c'était le défaut lui-même. Il regarde maintenant à 2100 ms.
- 2026-12-23 Séries et Terminés : leur nom est dans l'en-tête, le titre s'affiche tout de suite, rien ne change. Retour de jeu : le nom n'est pas réaffiché, rien ne change.
- 2026-12-23 Round 1 : sécurité PASS, code PASS, aucun finding. Retouches du test seul : boucle bornée, un nom. Titres masqués : le nom suit les mêmes durées et disparaît à 2000 ms au lieu de 2200 ; demi-opacité inchangée à 1800 ms.
- 2026-12-23 Round 1 : rendu PASS (textes et durées relus sur les 4 planches). Base 6e2ef36d (#72) intégrée avant les suites, sans conflit.
- 2026-12-23 Suites sur 3981b3a1 : 273 binaires, 3428 verts, 3 rouges, 9 ignorés. Les 3 rouges mesurent des durées réelles du fil de l'émulateur (emu.rs, nds_emu.rs, sans App) pendant que d'autres compilations tournaient. Rejoués 3 fois : tout vert 2 fois, 2 des 3 rouges au 2e passage. Non rejoués sur la base.
