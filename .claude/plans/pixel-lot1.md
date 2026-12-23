# pixel-lot1 — rien ne déborde (revue pixel du 23/12)

Base : console-build 067ac502. Branche : claude/pixel-lot1-188d. Lot dispatché par l'orchestrateur.
Objectif : en 640×480 et 720×480, français et anglais, styles pixel et normal : aucun texte hors écran, aucune légende sur une autre, aucun texte sur la fente.

## Tâches (numéros de la revue)
- [x] 1. Question du mode enfant sur deux lignes (684 px sur 640).
- [x] 2, 3. Aucun pied de menu sous un clavier (surnom, serveur, compte, code de synchro).
- [x] 4. Studio, code couleur : deux légendes, RETOUR et RÉINITIALISER.
- [x] 5. Récupérer les images : la croix sort de la fente, entre les deux cartouches.
- [x] 6. Liaison liée : TERMINER (anglais : UNLINK).
- [x] 7. Liaison, choix : MODE a la même marge que les autres légendes.
- [x] 34. Messages de deux lignes : interligne d'une rangée entière en style pixel.
- [x] 10. SETUP devient À RÉGLER.
- [x] 16. Date du réglage de l'heure : jour, mois, année en français.
- [x] 44. Invitation : VEUT JOUER.
- [x] Tests rouges avant, verts après ; rendus et mesures dans art-work/pixel-lot1/.
- [x] Relectures, PR #66 vers console-build.

## Décisions
- 2026-12-23 n° 5 : la croix seule entre les cartouches, sans le mot CHOISIR. Sur le fond du menu le mot deviendrait illisible en thème clair, et il ne tient pas à côté de LANCER.
- 2026-12-23 n° 6 : anglais « Unlink », car « End » est déjà la clé de « Fin ».
- 2026-12-23 n° 34 : c'est le style pixel qui était en défaut (20 px d'interligne pour 16 px de capitales, les accents touchaient la ligne du dessus) ; le style normal passe de 27 à 28 px, une rangée entière pour les deux.
- 2026-12-23 trouvé à la relecture : l'aide du clavier sortait de l'écran de 9 px à gauche (640, français, style normal). Corrigé ici, l'écran est touché par les n° 2 et 3 : les deux colonnes se rapprochent quand la place manque.
- 2026-12-23 n° 44 : le nom par défaut est traduit aussi (« Joueur 1 veut jouer »).
- 2026-12-23 [PRÉEXISTANT base] question posée à l'orchestrateur : en style normal, NON CONNECTÉ recouvre RETROACHIEVEMENTS (41 px) et NON recouvre RÉGLER AUTOMATIQUEMENT (15 px) en 640 français. Mise en page commune à tous les menus, laissée hors du lot sans réponse contraire.
- 2026-12-23 [PRÉEXISTANT base] tests/romm_ui.rs ne compile pas avec la fonction romm (6 lignes attendues contre 3) ; la CI ne lance aucun test.
- 2026-12-23 orchestrateur : les deux chevauchements libellé/valeur du style normal vont dans un lot suivant.
- 2026-12-23 round 1 (0dde9363) : sécurité PASS ; reviewer FAIL (1 majeur, 6 mineurs) ; design FAIL (1 majeur préexistant, 2 mineurs). Corrigé : le jour choisi survit à un mois plus court, et peut monter à 31 avant le choix du mois en français ; REJOINDRE dégagé de ses flèches en style normal (écran du lot, correctif local) ; un surnom long est raccourci, jamais « VEUT JOUER » ; la croix et les noms s'affichent sans attendre les cartouches ; message vide sans plantage ; guide et tests « Unlink » ; claviers mesurés comptés.
- 2026-12-23 laissés : RÉINITIALISER à 3 px de la fente (640, français, pixel), le mot est demandé et la taille des légendes est hors périmètre ; aide du clavier décentrée de 7 px, préexistant.
- 2026-12-23 round 2 (b7369a36) : reviewer PASS, sécurité PASS, rendus PASS. Derniers mineurs corrigés avec tests : pas d'espace double après un surnom raccourci, le jour voulu est oublié une fois la date validée. Assumé : « 31 FÉVR » peut s'afficher tant qu'on règle le jour ; la date enregistrée existe toujours.
