# Lot pixel 7 : plus rien de lissé

Base : origin/console-build be9eaf81 (aucun SHA dans le titre de la tâche). Branche : claude/pixel-lot7-7b3e. PR vers console-build, le pilote fusionne.
Source : art-work/revue-pixel/RAPPORT.md, lot 7, écrans 37 à 41, 43, 46, et le « AN SD CARD », la petite police et le 0 barré.

- [x] Captures et mesures avant (harnais du lot 6)
- [x] Tests rouges sur la base : `slot-ui/tests/pixel_hard_edges.rs`, `slot/tests/pixel_whole.rs`
- [x] Icônes en pixels : son, lumière, casque, liaison, cadenas, Wi-Fi, éclair, ourson
- [x] Studio : mots à taille entière, pastilles et cercle en escalier, points carrés, imprimante et papier à l'échelle 1
- [x] Noms des cœurs dessinés à part, à l'échelle 1
- [x] BASE OS : une marque pixel comme celle de Floppy, les deux offres à l'échelle 1
- [x] À propos : une étiquette dessinée à la taille de l'écran
- [x] Clavier : lettres aux multiples entiers de la police
- [ ] Captures après, mesures, planches, RAPPORT.md
- [ ] PR, relectures code, sécurité et design (2 tours au plus), CI
- [ ] Suites slot-ui et slot complètes sur la tête finale, ménage, worker_done

## Décisions
- 2026-12-23 : tout ne change qu'en style pixel. Le style normal reste au pixel près, sauf « AN SD CARD ».
- 2026-12-23 : À propos ne passait pas la mesure (étiquette réduite à 0,92 en 640, texte de 8,5 px) : elle est refaite en pixel. Coût si faux : un fichier à retirer.
- 2026-12-23 : BaseOS n'est plus une cartouche en pixel, mais une marque. Le système BaseOS n'est pas touché.
- 2026-12-23 : cartouches, cartes de circuit, câble et ticket imprimé sont des photos, hors mesure.

## Handoff (2026-12-23, 2e bascule)
- État : PR 80 ouverte vers console-build. Relectures du round 1 faites sur 064bee11 : sécurité PASS, code FAIL, design FAIL. console-build #79 (lot 6) fusionnée en local dans d9822a43, sans conflit ; rien n'a été compilé ni testé depuis. Aucun correctif écrit.
- Paniques `cart.rs:988` : élucidées, préexistantes, signalées dans la PR, pas corrigées. Le moule est choisi d'après la taille du fichier d'étiquette (`home_mould_of`, `label_dims`, gardée 5 s) : fichier disparu entre `label_art` et `cart_face_with` = 193x86 devient 269x92. Reproduit au même index par un test jetable (supprimé).
- Style normal, avant (be9eaf81) contre b67ccf27 : écarts vus = À propos (AN SD CARD, hash), codes et QR tirés au hasard, image du jeu, boutons du guide (#78), barres Wi-Fi présentes ou non selon le rendu (vu aussi entre deux rendus du même exécutable).
- Preuves dans art-work/pixel-lot7 : avant/, apres/ (b67ccf27, 3 scènes refaites), reprise/, planches.py (14 planches), pr.md. RAPPORT.md pas écrit (modèle : pixel-lot6/RAPPORT.md).

### Round 1, à corriger (tout est [PR])
- [ ] M1 code : `switch_pixel` (app.rs:7957) change le style même si `relaunch_for_faces` ne relance pas (sauvegarde retenue) : noms de cœurs absents ou en double, papier du Studio étiré. N'appeler `set_pixel` que si la relance est décidée. Test d'abord, avec une sauvegarde retenue.
- [ ] M1 design : icônes du clavier à traits de 1 case contre 2 pour les lettres. Redessiner BACKSPACE, RETURN, SHIFT, SPACE en traits de 2 cases (`pixel_icon.rs`) et agrandir « #+= » (WORD_PX 16 donne 14, viser 28 si la touche a la place).
- [ ] m1 design : icônes du clavier décentrées de 1 px. Piste : enlever l'arrondi `/ CELL * CELL` de `start` dans `coverage`.
- [ ] m2 design : BASE OS sur 7 cases de haut (21 px), espacement et ligne de base de FLOPPY (`pixel_brand.rs`, aujourd'hui Size::T2X3 = 24 px).
- [ ] m3 design : À propos 640, « README. » touche l'encoche : `NOTCH.1` 40 à 32.
- [ ] m4 design : À propos, bords droits à 612 et 606 : panneau à MARGIN, et compter l'avance de la dernière lettre.
- [ ] m5 design : © illisible : écrire « (C) » en pixel et retirer le glyphe ajouté à S2.
- [ ] m1 code : À propos du build RG DS+ (frontend.rs:2896, `ds_sticker_face`) reste lissé en pixel : le traiter, ou demander au pilote de l'exclure et l'écrire dans la PR.
- [ ] m2 code : `core_names.rs` teste le mauvais « plus petit support » : boucler sur tous les plateaux à leur zoom réel (Master System, Game Gear, PS1, PSP à 1,0).
- [ ] m3 code : test App en pixel du choix du cœur : 2 noms de support, 1 de puce, échelle 1, sur la pièce.
- [ ] m4 code : frontend.rs:2811, textures BaseOS inutiles en pixel : partager `face` comme `slot_face`.
- [ ] Captures manquantes : volume, luminosité, avance rapide (groupe `c` du banc, captures `hud-*`), casque et charge si atteignables. SUNLIGHT et HEADPHONES_MUTED jugés confus dans la source.
- Non prouvés : `made_for == wanted` compare un zoom f32 (app.rs:10386) ; l'éclair de charge perd son halo en pixel.
- Préexistants signalés par le design : 0 barré de la grande police (T2) lu comme un 8 ; logo FLOPPY à liseré ; titre « COULEUR DE COQUE » coupé en normal 640 ; coins lissés de `liaison-invitation` (à revoir après #79).

### Pièges
- Le banc se lance depuis `rendu-angle/` (DLL ANGLE à côté de l'exécutable) : `bash rendre.sh <dossier> rendu-angle/apres.exe "groupe1 groupe2" "640 fr,720 en normal"`. Lancé depuis cargo-target, il panique (`gfx.rs:23`) et reste bloqué. Après compilation du banc, recopier l'exécutable dans rendu-angle/apres.exe.
- Fichiers en CRLF. Une autre copie du dépôt compilée dans le même cargo-target mélange les builds.
