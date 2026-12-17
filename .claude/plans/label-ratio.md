# Ledger — label-ratio (lot A, étiquettes NES/SNES/MD)

Branche claude/label-ratio-d3862c, base origin/console-build 60c8075. Push/PR/merge : humain.

## Cases
- [x] Test rouge : `a_real_label_keeps_its_scans_shape`, `a_real_label_is_only_ever_shrunk`
  (crates/slot-ui/tests/house_label.rs:74, :95). Avant fix, sur console : 2 échecs,
  « Nes 365x600 became 1024x901 ». Après : 15/15.
- [x] Fix : `kept_shape` (crates/slot-ui/src/house_label.rs:40), appelé par `Label::full`
  (:417). Forme du scan gardée, réduction seule, plafond = plus grand côté de `size(platform)`.
  Prémultiplication alpha inchangée. Étiquette générée (titre/logo) inchangée.
- [x] Appelants vérifiés : make.rs `real_label` ← jobs.rs:126 (ScreenScraper), floppy_set.rs `real`
  (disques/NDS hors Label::full). Affichage : cart.rs `cart_face`/`label_art_from` → cover vers
  `label_size(cart)` ; studio_faces, label_cache, server/carts, fetch_faces recadrent tous vers le puits.
  `size()` seul : `Label::from_png` (inchangé), test render_nds_card.
- [x] Tests mis à jour (ancien recadrage figé) : house_label.rs unitaires (2), tests/house_label.rs
  `gb_real_label_keeps_its_scans_size`, slot/tests/art_jobs.rs l.102/406/686 (600x310).
- [x] Vérif : clippy aarch64 slot-ui (± nds) exit 0 ; slot --lib --bins --tests device (± nds) sans
  avertissement, seuls `input`/`render_studio`/`render_fetch_art` ne compilent pas hors host
  (préexistant). Tests console : slot-ui lib house_label 18/18, tests/house_label 15/15,
  art_make 6/6, art_jobs 33/35 — 2 échecs PRÉEXISTANTS (URL du .json floppy-art comptée,
  floppy_set.rs:126 + jobs.rs:169, dépend de l'ordre des tests).
- [x] Console : captures avant/après NES US, SNES US, SFC/PAL, Genesis ; Famicom et MD JP simulés
  sur PC (aucun jeu japonais dans la bibliothèque). Binaire et étiquettes d'origine remis.
- [x] Review r1 : reviewer PASS (2 mineurs corrigés : doc floppy_set, nom de test), sécurité RIEN,
  design PASS sauf SFC/PAL (voir suivi).

## Régénération
Pas automatique : `covers::targets` / `rom::art_targets` ne visent que les carts sans étiquette.
Les étiquettes déjà sur la carte restent recadrées jusqu'à « Remplacer toutes les images »
(ArtJob::ReplaceAll), ou suppression de Labels/<SYS> puis « images manquantes ». Aucun code requis.

## Suivi (hors lot)
- SFC/PAL avec scan US (ex. Super Mario World Europe → scan région us) : puits 2,92 contre scan 2,33,
  le haut (titre) reste coupé. Piste : ancrer le recadrage en haut quand l'écart de ratio est grand.

## Texte de PR
Keep a real label's own shape: crop it once, to the cart's well

`Label::full` cut real labels to `size(platform)`, a shape no mould's well has, then the shelf
cut them again to the well. Labels now keep their scan's shape (only shrunk), and the shelf's
cover does the one crop. NES US, Famicom, SNES US, Genesis, MD JP labels show their logo and
edge marks again. Existing labels change after "Replace all art".

🤖 Generated with [Claude Code](https://claude.com/claude-code)
