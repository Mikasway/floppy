# UMD : photo de l'UMD par jeu comme face  (classe: borné)
But: un jeu PSP avec `Labels/PSP/<stem>.card.png` montre la face avant de son UMD (gabarit ScreenScraper + art du disque) à la place de l'UMD générique, découpée par la silhouette UMD existante.
Base: origin/console-build (c235157)   Branche: claude/umd-card-photo-k3m8
Vérif: cargo test --workspace --exclude slot --no-fail-fast + cargo test -p slot-ui --features nds + cargo clippy --workspace --exclude slot --all-targets + check aarch64 slot --tests + build console device,nds
Hors périmètre: nouvelle coque UMD (umd.png garde sa silhouette, IoU 0,986 avec le gabarit), PS1, NDS, floppy_set.rs, art.rs (decode_png_bytes, lot dédié), zone STABLE (make-release.sh, console-tests.sh), feature cargo psp.

## Tâches
- [x] 1. Données (hors dépôt) : art-work/umd-cards/<stem>.card.png pour les 69 supports au gabarit A (bbox alpha (15,7)-(589,589)) de art-work/sky-cache/psp/textures/screenscraper, nom du jeu via db.xml ; 10 variantes zoomées et moyeux troués écartés, listés. Script dans tools/ ? NON : script jetable hors dépôt (données CC BY-NC-SA).
- [x] 2. Rust : cart.rs — pour Platform::Psp, si `slot_store::card_photo` trouve `<stem>.card.png`, face = photo ajustée à UMD_W×UMD_H puis découpée par `umd_mask()` ; sinon chemin actuel (umd_face, repli « image à coin transparent » cart.rs:332-338 conservé). Réutiliser crates/slot-ui/src/card_photo.rs (photo_at, fit_card, cache LRU) sans le dupliquer. Pas de feature.
- [x] 3. Test : crates/slot-ui/tests/umd_card_photo.rs — photo asymétrique (rouge gauche / bleu droite) → cart_face PSP utilise la photo, découpée par la silhouette (coins haut transparents, centre opaque), pas de miroir ; sans .card.png → face inchangée.
- [x] 4. Rendus avant/après (étagère + console) dans wt/umd-shell-photo-renders/{before,after}/, montrés à l'humain AVANT review.
- [x] 5. Correctifs r1 : clé du cache serveur (carts.rs key) inclut le mtime de `<stem>.card.png` (+ test server_carts) ; commentaire KEPT (~200 KB) ; test repli comparé à `umd_face` (exporté).
- [ ] 6. Review r2 reviewer (Opus) + security-reviewer (Sonnet).
- [ ] 7. Merge dans console-build sur OK humain.

## Design
Surfaces: face de la cartouche PSP (étagère, console ouverte/fermée).   Maquette: non — on remplace une texture par une photo réelle, rendus avant/après tiennent lieu de validation.
États: avec .card.png · sans (UMD générique) · .card.png illisible/trop gros (repli générique) · photo non carrée (étirée à 224×224 comme NDS).
Écran unique 720×720, pas de thème/langue concernés.

## Décisions / rulings
- 2026-12-17 Tâche 1 : 65 .card.png (seuil bbox alpha>=128 = (15,7,589,589), moyeu r<130 opaque) ; 14 écartés (10 zoomés, 3 moyeux troués dont Exit 2, MGS Digital Graphic Novel bbox (14,7)) listés dans art-work/umd-cards/_rejected.txt. Copie telle quelle : fit_card recadre seul sur le bbox alpha>=128.
- 2026-12-17 Tâche 2 : `mod card_photo` sorti de cfg(nds) (contenu déjà générique, rien déplacé) ; PSP : photo -> clip_to_silhouette(spec(Umd)) avant umd_face.
- 2026-12-17 Tâche 4 : « avant » = même rendu sans .card.png (chemin identique à c235157, prouvé par le test sans photo).
- 2026-12-17 Pas de nouvelle coque : les 79 supports SS sont un gabarit dessiné identique au pixel (69/79), aucun relief ; umd.png actuel a déjà la silhouette (IoU 0,986). Coût si faux : refaire une coque plus tard avec de vraies photos.
- 2026-12-17 Photos par jeu = `.card.png` (convention NDS), ancien chemin coin transparent gardé en repli.
- 2026-12-17 Données hors dépôt (art-work/umd-cards), licence SS CC BY-NC-SA.
