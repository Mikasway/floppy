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
