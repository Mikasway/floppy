# Lot mots 1 : noms de série courts, « Défaire » qui dit quoi

Base : origin/console-build 5930a32a. Branche : claude/mots-1-4b7e. PR vers console-build, le pilote fusionne.
Source : brief du pilote (2 demandes du propriétaire, 2026-12-23), art-work/pixel-lot4 et pixel-lot5.

- [x] Table des noms courts (`series_short.rs`), l'en-tête prend le premier nom qui tient
- [x] Même verbe partout, trois messages de confirmation, `fr.po` et `floppy.pot`
- [x] Tests : `slot-ui/tests/short_series_names.rs`, `slot-ui/tests/undo_words.rs`, `slot/tests/undo.rs`
- [x] Rouges sur l'ancien code
- [x] Captures avant/après, planches, RAPPORT.md
- [ ] PR, relectures code, sécurité et design (2 tours au plus)
- [ ] Suites slot-ui et slot complètes sur la tête finale, ménage, worker_done

## Décisions
- 2026-12-23 : en style normal, 29 séries débordaient à « 200/200 » en 640, dont Castlevania, qui n'a pas de nom court. Le nom descend donc jusqu'à 17 px au lieu de 20 (capitales de 12 px, comme la plus petite taille du style pixel) avant de passer au nom court. Coût si faux : une constante.
- 2026-12-23 : dans les états, X garde « Défaire » seul en français. « Défaire la sauvegarde » (241 px en pixel, 275 en normal) ne tient pas entre les points et Charger en 640. Le menu en jeu dit le verbe et la chose, et le message confirme.
- 2026-12-23 : un effacement refusé par la carte n'affiche pas « Sauvegarde défaite ». Rien d'autre ne change dans la logique.
- 2026-12-23 : le menu PSP (`card/System/external/psp.sh`) dit encore « Annuler sauvegarde ». `card/` est hors lot : signalé, pas touché.

## Relectures
- Round 1 (58e84e8e) : sécurité PASS (1 mineur), code FAIL (3 mineurs), design FAIL (1 mineur). Tous corrigés : « Jeu réinitialisé » devient « Jeu redémarré », pas de « Sauvegarde défaite » si l'état évincé ne revient pas, commentaires. « Samurai » devient « SamSho ».
