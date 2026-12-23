# suivi-web-4 — origine « avant partie liée » et adresse d'un dossier (page de l'accès web)

Base : console-build 9e7a224e. Branche : claude/suivi-web-4-6e1b. Lot dispatché par l'orchestrateur, web/ seul.

## Tâches
- [x] 1. Origine « link » (PR 64) nommée en français et en anglais ; reprise gardée par la console (origine « console ») : déjà bien dite, prouvé par un test.
- [x] 2. buildPath refuse « . », « .. », « / » et « \ » dans un segment, sans appel à la console : la page dit « introuvable sur la carte ».
- [x] Tests rouges avant, verts après ; capture dans art-work/suivi-web-4/.
- [x] Relectures, PR 67 vers console-build. CI et worker_done : voir la PR.

## Décisions
- 2026-12-23 le refus reprend la phrase « not found » de la console : aucun texte ni cas nouveau dans les pages.
- 2026-12-23 round 1 (b32ec01c) : sécurité PASS ; code FAIL pour 1 mineur, corrigé : un nouveau dossier tapé « a/b » est refusé pour son nom (phrases de la console déjà connues), pas comme introuvable.
- 2026-12-23 [PRÉEXISTANT base], à arbitrer : le titre d'un dossier de la carte vient de l'adresse (`label`, `rlabel`), un lien peut donc encore l'intituler autrement.
