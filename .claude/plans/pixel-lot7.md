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

## Handoff (2026-12-23)
- État : b67ccf27 poussée (code du lot 58f8fc10, console-build #78 fusionnée). Pas de PR, aucune relecture, suites complètes pas encore lancées (binaires de test compilés). Clippy propre sur b67ccf27.
- Verts sur b67ccf27 : `slot pixel_whole`. Verts avant la fusion de #78 : `pixel_hard_edges`, `core_names`, `sticker`, `icon`, `lettering`, `studio_view`, `studio_faces`, `studio_ui`, `update_ui`, `core_picker`. Rouges sur la base be9eaf81 : `pixel_hard_edges` (116 faces sur 117), `pixel_whole` (130 défauts au Studio, offre à 317x187).
- 636 captures après, faites sur b67ccf27. À élucider : deux paniques `cart.rs:988` (`paste_label`, index 66395 pour une longueur de 66392) dans `systeme-640-fr-normal` et `systeme-720-fr`, fils `slot-carts-*`. Absentes du rendu fait avant la fusion de #78 et du rendu « avant ». Cause inconnue.
- Style normal comparé avant la fusion de #78 : seuls écarts vus, « AN SD CARD », codes et QR tirés au hasard, image de jeu et icône Wi-Fi qui changent d'un rendu à l'autre. À refaire sur la tête finale.
- Mesures restantes : cartouches, cartes de circuit et câble (photos), fond du serveur imprimante et ticket, corps translucide uni des touches, ombre de la coche, bouton 20x20 de `serveur-fermeture`.
