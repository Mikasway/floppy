# Menu pause PSP — reprise sûre (état automatique à Éjecter)

Base : console-build 879f4a05. Source : fa41d92d (cherry-pick sans conflit → 074ff216).
Branche : claude/psp-pause-auto-state-6ee9. Cadrage : brief orchestrateur (task_fc7bc1d95239).

## Tâches
- [x] Cherry-pick fa41d92d
- [x] M1 : état réservé `<prefix>.floppy-resume.ppst` écrit à Éjecter (reprise active), reprise ne charge que lui, message gardé, absent/illisible = démarrage normal
- [x] m1 : psp.sh suit `resume_insert=1` de Config/slot.state (en plus des deux marqueurs)
- [x] m2 : un seul patch `floppy-pause-menu.patch`, build-sdl.sh l'applique une fois
- [x] Tests card/test-psp.sh (trois conditions + purge)
- [ ] Build PPSSPPSDL (compilation du patch)
- [ ] Review r1 (reviewer Opus + security-reviewer Sonnet)
- [ ] Essai console du M1 (après OK orchestrateur)
- [ ] PR vers console-build (pas de merge, pas de ligne Design)

## Décisions
- 2026-12-22 m1 : marqueurs psp-pause-menu ET psp-resume-state ET resume_insert=1 (validé par l'orchestrateur, msg_a441d7fbbfaf). Limite : le départ propre (A maintenu) n'est pas transmis à psp.sh → lot de suivi. Coût si faux : PPSSPP reprend alors que le joueur voulait repartir de zéro.
- 2026-12-22 état réservé consommé au chargement (supprimé après la tentative) — sinon une session finie sans Éjecter (coupure, plantage) relancerait un état ancien, le scénario M1. Coût si faux : un plantage juste après la reprise perd le point de reprise (pas la sauvegarde du jeu).
- 2026-12-22 reprise coupée → psp.sh supprime `*.floppy-resume.ppst` — sinon un état d'avant, jamais consommé, serait repris après des sessions jouées sans reprise. Coût si faux : on perd les points de reprise des autres jeux quand on coupe la reprise.
- 2026-12-22 homebrew sans PARAM.SFO : préfixe vide → boutons d'état désactivés, aucune écriture ni reprise (garde IsValid + prefix non vide). Prouvé par lecture, pas en réel.
