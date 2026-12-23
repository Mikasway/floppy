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
- [ ] Captures après, mesures, planches, RAPPORT.md
- [ ] PR, relectures code, sécurité et design (2 tours au plus), CI
- [ ] Suites slot-ui et slot complètes sur la tête finale, ménage, worker_done

## Décisions
- 2026-12-23 : tout ne change qu'en style pixel ; le style normal reste au pixel près (empreintes prises sur la base).
- 2026-12-23 : les icônes d'alerte jaunes suivent aussi l'or (« tout ce qui est jaune ou or »). Coût si faux : trois lignes à rendre.
- 2026-12-23 : jaune du bouton B, contacts de la fente, coques et photos ne changent pas : ce sont des objets, pas une couleur d'interface.
- 2026-12-23 : les mots posés à côté des vieux boutons gardent l'ancienne police (lot 5).

## État à la migration (2026-12-23)
- Fait : code, relectures du 1er tour (code, sécurité, design) et tous leurs points corrigés dans 112f77c7, `console-build` à 6e2ef36d fusionnée, clippy hôte et `slot/nds` propres, CI verte sur 112f77c7.
- Rouge : `cargo test -p slot-ui --example export_font`. Le 0 de la police a changé, les fichiers exportés datent. Lancer `cargo run -p slot-ui --example export_font`, puis ajouter les fichiers modifiés un par un.
- [ ] Suite slot-ui à refaire : 1 échec, celui-ci, sur 112f77c7.
- [ ] Suite slot complète : jamais finie sur ce lot. Seuls les tests visés sont passés, avant les corrections du 1er tour.
- [ ] Captures après : à refaire toutes, le lot de rendus a été coupé en route. Puis mesures, planches, RAPPORT.md.
- [ ] 2e tour de relecture code et design, sur les corrections seulement.
- [ ] Ligne `Design:` du corps de la PR 76, encore « NON VÉRIFIÉ ».
- Préexistant, hors lot : `unlock_popup_face` redessine un titre de succès démesuré caractère par caractère (gel possible). Le message d'un succès débloqué garde l'ancienne police.
