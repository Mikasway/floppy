# page-copies — rendre une copie depuis la fiche d'un jeu (page de l'accès web)

Base : console-build 067ac502. Branche : claude/page-copies-4d7a. Lot dispatché par l'orchestrateur, web/ seul.

## Tâches
- [x] 1. Copies d'un jeu (API de la PR 62) : liste, « Rendre cette copie », confirmation, refus dits en clair, origine inconnue acceptée.
- [x] 2. BrowseView : dossier figé au moment du geste (envoi multiple, suppression, déplacement, nom, nouveau dossier).
- [x] 3. Panneaux « Déplacer » et « Renommer » : amenés à l'écran, nom long sans débordement.
- [x] Tests rouges avant (8), verts après ; captures et mesures dans art-work/page-copies/.
- [ ] Relectures, PR vers console-build, CI verte, worker_done.

## Décisions
- 2026-12-23 les copies de sauvegardes sont sous les sauvegardes, celles d'états sous les états : rendre une sauvegarde met l'état de reprise en copie, on le retrouve là où on le cherche.
- 2026-12-23 cinq copies montrées, les autres derrière un bouton : la console peut en garder dix par origine et par fichier.
- 2026-12-23 `complete: false` est dit même sans aucune copie : se taire ferait croire qu'il n'y en a pas.
- 2026-12-23 changer de dossier ferme les panneaux « Déplacer » et « Renommer » : leur fichier n'est plus montré.
- 2026-12-23 ecc-typescript-reviewer (c451d419) : 11 points, tous corrigés sauf le bandeau « n fichiers envoyés », encore montré après un changement de dossier. Un compteur `version` dans la fiche remplace la relecture à l'activation des onglets ; un refus qui arrive une fois la page quittée passe par le message court.
- 2026-12-23 round 1 (dbb3b2d4) : sécurité PASS ; reviewer FAIL (1 majeur, 6 mineurs) ; design FAIL (1 majeur, 5 mineurs). Tous les [PR] corrigés, sauf « Restaurer » : « Rendre cette copie » est le texte du brief.
- 2026-12-23 [PRÉEXISTANT base], à arbitrer : `..` accepté dans l'adresse d'un dossier (la page liste alors un autre dossier que son titre) ; Modal sans role dialog ni piège de focus ; refus perdu si on quitte la page Fichiers ; racine « card » et « .. » dans « Déplacer ».
