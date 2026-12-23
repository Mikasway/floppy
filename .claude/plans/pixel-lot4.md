# Lot pixel 4 : un or, une police de titre

Base : origin/console-build ddaf0ed9. Branche : claude/pixel-lot4-3e8d. PR vers console-build, le pilote fusionne.
Source : art-work/revue-pixel/RAPPORT.md, lot 4, écrans 19, 21 à 24, 31, 32, 42, et l'ajout sur le Studio.

- [x] Captures avant (harnais du lot 3)
- [x] Tests rouges : `slot-ui/tests/one_gold.rs`, `slot/tests/rack_name_pixel.rs`, `slot/tests/studio_view.rs`
- [x] Un or : en-tête de série, compteur, trophées, coches, cases, alertes
- [x] Police des titres : en-têtes, SUCCÈS, mise à jour, heure, batterie, compteur
- [x] Titre long en deux lignes équilibrées
- [x] Nom d'étagère et nom du jeu : passage d'un coup, sans fondu
- [x] Studio : ligne choisie dans l'or de la coche
- [x] Captures après, mesures, planches, RAPPORT.md
- [x] PR, relectures code, sécurité et design (2 tours au plus), CI
- [x] Suites slot-ui et slot complètes sur la tête finale, ménage, worker_done

## Décisions
- 2026-12-23 : tout ne change qu'en style pixel ; le style normal reste au pixel près (empreintes prises sur la base).
- 2026-12-23 : les icônes d'alerte jaunes suivent aussi l'or (« tout ce qui est jaune ou or »). Coût si faux : trois lignes à rendre.
- 2026-12-23 : jaune du bouton B, contacts de la fente, coques et photos ne changent pas : ce sont des objets, pas une couleur d'interface.
- 2026-12-23 : les mots posés à côté des vieux boutons gardent l'ancienne police (lot 5).

## Clôture sur swayver (2026-12-23)
- `console-build` à 35c361e1 fusionnée (e4dad104). slot-ui : 748 réussis, 0 échec sur b109aea2, code identique ensuite. slot : 2720 réussis, 1 échec intermittent hors lot (`romm_api pairing_requests_send_no_authorization`, vert 5 fois sur 5 ensuite). Clippy propre.
- Suites à lancer avec `SLOT_LANG=en` sur un Windows en français, depuis `C:`.
- 2e tour : sécurité PASS ; code, un mineur corrigé (barre du compteur à 4 px) ; design, aucun FAIL, des états sans capture (ligne du corps de la PR 76).
- Fusion avec la PR 74 : en pixel, le titre prend la place du nom au même instant (b109aea2), testé, arrivé après la relecture de code.
- 2026-12-23 : restent coupés à côté du compteur en 640 : Teenage Mutant (12/112 et plus), Zelda (200/200). À accepter par le propriétaire.
- Préexistant, hors lot : `unlock_popup_face` redessine un titre de succès démesuré caractère par caractère ; le message d'un succès débloqué garde l'ancienne police ; le 0 barré de la petite police se lit comme un 8 ; le titre de mise à jour est 6 px plus bas en français.
