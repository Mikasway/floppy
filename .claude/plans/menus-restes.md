# menus-restes (base 3f8c2627)
But : trois restes de la PR 45, une PR vers console-build. Merge par l'orchestrateur.
Hors lot : tout le reste des menus.

## État des lieux
1. Carte vide : l'étagère affichait le fond et la barre, sans un mot. Même mur muet quand tous les jeux, ou toutes les étagères, sont masqués.
2. Visibilité, B : « Cancel » en anglais, « Fin » en français. Tout y est fait aussitôt : B n'annule rien.
3. START sur une étagère vide : NON reproduit. Sans jeu, le mur se pose sur Récents, qui n'est pas une étagère de console : START n'y fait rien et n'est pas proposé (test `start_on_an_empty_shelf_hides_nothing`, vert sur la base).
   Réel en revanche : START masquait les étagères jusqu'à la dernière, et X tous les jeux ; le mur restait vide, redémarrage compris (tests rouges sur la base).

## Tâches
- [x] 1. Message sur le mur sans jeu
- [x] 2. « Done » / « Fin »
- [x] 3. Dernière étagère visible gardée, « Gardez une étagère visible »
- [x] Rendus, mesures, suites complètes, relectures, PR 52, CI

## Décisions
- 2026-12-22 trois messages : aucun jeu trouvé, tout masqué, mode étagère Collections sans collection — « copiez des jeux » serait faux sur une carte pleine. Coût si faux : un texte.
- 2026-12-22 « Done » plutôt que « Back / Retour » : « Retour » laisse 7 px entre deux légendes en pixel 640 (minimum 8) ; « Done » est déjà le mot du B de l'horloge. Coût si faux : un texte.
- 2026-12-22 le garde-fou vaut aussi pour X (jeux), même mur vide au bout. Coût si faux : une condition.
- 2026-12-22 Visibilité ouverte depuis un mur vide se pose sur une étagère à réafficher, sinon START n'y ferait rien. Coût si faux : trois lignes.
- 2026-12-22 mode enfant verrouillé : le message ne renvoie ni vers Visibilité ni vers les réglages, fermés.
- 2026-12-22 round 1 : sécurité PASS ; code FAIL, tout corrigé. GBA masquée rendait GBA Vidéo inaccessible (mur vide) ; série tombée à un jeu ; « Games/ » seul n'est pas lu, le message nomme les dossiers ; contour sombre des lettres pour un fond clair.
- 2026-12-22 en mode Collections, masquer le dernier jeu d'une collection n'est plus refusé (les étagères de consoles ont encore des jeux) : le mur vide le dit. Coût si faux : une condition.
- 2026-12-22 round design 1 : consigne « tout masqué » contradictoire, Gamebit est dans Outils, titre pas détaché ; corrigés. Test ajouté pour la série de deux jeux.
- Non testé par machine : le bloc de `frontend.rs` qui envoie le texte à l'écran (pas de banc pour le compositeur).
- 2026-12-22 suites : `slot-ui` complet vert (76 groupes). `slot` : 32 tests rouges sur la tête comme sur la base c7db954a sous Windows, 24 identiques ; les 8 autres rejoués seuls : 7 instables, 1 toujours rouge sur la base aussi. `link_invites` : 1 échec sur 12 des deux côtés.
