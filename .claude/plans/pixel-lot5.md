# Lot pixel 5 : derniers vieux boutons

Base : origin/console-build be9eaf81. Branche : claude/pixel-lot5-7c2e. PR vers console-build, le pilote fusionne.
Source : art-work/revue-pixel/RAPPORT.md, lot 5, écrans 27 à 29.

- [x] Banc de captures (états, visionneuse, guide, aides), images avant
- [x] Boutons V3 dans les trois écrans et l'aide du clavier, en style pixel et normal
- [x] Coche des captures choisies : celle des jeux terminés ; point de l'état choisi dans l'or
- [x] Test `slot-ui/tests/album_legends.rs`, rouge sur l'ancien dessin
- [ ] Relectures code, sécurité et design (2 tours au plus), PR
- [ ] Suites slot-ui et slot complètes sur la tête finale, RAPPORT.md, ménage, worker_done

## Décisions
- 2026-12-23 : le bandeau sombre des états et des captures reste. La barre de slot, plus haute, cacherait la photo ; le plan de finition ne demande que les boutons.
- 2026-12-23 : « Fin » au lieu de « Retour » dans les états et la grille des captures (règle `leave_word`, déjà celle de l'étagère) ; « Défaire » en français pour X : « Annuler » veut dire sortir partout ailleurs (relectures sécurité et design).
- 2026-12-23 : compteur « 23/25 » au lieu de « 23 sur 25 », pour tenir à côté de quatre légendes jusqu'à 200 captures.
- 2026-12-23 : les anciens boutons sont supprimés de `plate.rs`, plus rien ne s'en servait hors des tests.
