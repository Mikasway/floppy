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
- [x] Captures après, mesures, planches, RAPPORT.md
- [x] PR, relectures code, sécurité et design (2 tours au plus), CI
- [x] Suites slot-ui et slot complètes sur la tête finale, ménage, worker_done

## Décisions
- 2026-12-23 : tout ne change qu'en style pixel. Le style normal reste au pixel près, sauf « AN SD CARD ».
- 2026-12-23 : À propos ne passait pas la mesure (étiquette réduite à 0,92 en 640, texte de 8,5 px) : elle est refaite en pixel. Coût si faux : un fichier à retirer.
- 2026-12-23 : BaseOS n'est plus une cartouche en pixel, mais une marque. Le système BaseOS n'est pas touché.
- 2026-12-23 : cartouches, cartes de circuit, câble et ticket imprimé sont des photos, hors mesure.

- 2026-12-23 : la RG DS+ prend en pixel la même étiquette À propos que les autres, avec « DSOS » comme nom de système.
- 2026-12-23 : le style ne change qu'avec le redémarrage. Avec une sauvegarde retenue, il attend le démarrage suivant.

## Relectures
- Round 1 (064bee11) : sécurité PASS, code FAIL (1 majeur, 4 mineurs), design FAIL (1 majeur, 5 mineurs). Tous corrigés.
- Round 2 (51875435) : sécurité PASS ; code FAIL sur 2 mineurs (fondu du titre, « BASEOS » sur RG DS+), corrigés dans 36bdfb11 ; design FAIL sur 1 mineur (lettre de contrôle décentrée de 1 px), corrigé dans b73cc7c2 et mesuré à 4/4 px. Pas de 3e tour : ces trois correctifs n'ont pas été relus.

## Preuves (b73cc7c2)
- slot-ui 760 réussis, slot 2726 réussis, clippy PC propre. Détail dans art-work/pixel-lot7/RAPPORT.md.
- `audio_jack the_route_watch_sees_dsos_replace_its_audio_config` échoue lancé depuis D:, passe depuis C: (chemin coupé sur « : »). Préexistant.
- `romm_ui` ne compile pas avec `--features romm` (6 lignes de menu contre 3 attendues). Fichiers identiques à la base, préexistant.
- `cart.rs:988` : panique préexistante si le fichier d'étiquette disparaît pendant la fabrication.
