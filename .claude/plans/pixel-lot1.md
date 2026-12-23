# pixel-lot1 — rien ne déborde (revue pixel du 23/12)

Base : console-build 067ac502. Branche : claude/pixel-lot1-188d. Lot dispatché par l'orchestrateur.
Objectif : en 640×480 et 720×480, français et anglais, styles pixel et normal : aucun texte hors écran, aucune légende sur une autre, aucun texte sur la fente.

## Tâches (numéros de la revue)
- [ ] 1. Question du mode enfant sur deux lignes (684 px sur 640).
- [ ] 2, 3. Aucun pied de menu sous un clavier (surnom, serveur, compte, code de synchro).
- [ ] 4. Studio, code couleur : deux légendes, RETOUR et RÉINITIALISER.
- [ ] 5. Récupérer les images : la croix sort de la fente, entre les deux cartouches.
- [ ] 6. Liaison liée : TERMINER (anglais : UNLINK).
- [ ] 7. Liaison, choix : MODE a la même marge que les autres légendes.
- [ ] 34. Messages de deux lignes : interligne d'une rangée entière en style pixel.
- [ ] 10. SETUP devient À RÉGLER.
- [ ] 16. Date du réglage de l'heure : jour, mois, année en français.
- [ ] 44. Invitation : VEUT JOUER.
- [ ] Tests rouges avant, verts après ; rendus et mesures dans art-work/pixel-lot1/.
- [ ] Relectures, PR vers console-build, CI verte, worker_done.

## Décisions
- 2026-12-23 n° 5 : la croix seule entre les cartouches, sans le mot CHOISIR. Sur le fond du menu le mot deviendrait illisible en thème clair, et il ne tient pas à côté de LANCER.
- 2026-12-23 n° 6 : anglais « Unlink », car « End » est déjà la clé de « Fin ».
- 2026-12-23 n° 34 : seul le style pixel change (20 px d'interligne pour 16 px de capitales, les accents touchaient la ligne du dessus) ; le style normal a déjà 27 px.
