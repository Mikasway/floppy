# saves-bornes

Seconde PR du lot, partie de la tête de saves-abri (PR 50). Trois points, aucun écran ni réglage.

- [x] `.sav` compressé (RZIP) reçu d'ailleurs : 16 Mio au plus une fois décompressé, 4096 morceaux au plus, fichier lu jusqu'à 64 Mio. Au-delà, erreur de lecture : le jeu s'ouvre sans la sauvegarde, n'écrit rien par-dessus et l'alarme le dit. (`rzip.rs`)
- [x] `Backups/sync` : après l'arrivée d'une sauvegarde, ses copies au-delà des 10 plus récentes partent. (`backup_purge.rs`)
- [x] Alarme de lecture : nomme le fichier, reste tant qu'il ne se relit pas, s'éteint ensuite. (`held_saves.rs`)
- [x] Tests rouges avant, verts après (`tests/save_bounds.rs`)
- [ ] Relectures, CI

## Décisions
- Purge au nombre, pas à l'âge : l'horloge d'une console peut être fausse. La copie qui vient d'être faite reste toujours, quelle que soit sa date. Coût si faux : 10 versions par fichier restent sur la carte.
- Rien n'est effacé si la carte n'a pas la sauvegarde du jeu, ni la dernière copie connue qui ne soit pas vide. Seules les copies de la sauvegarde qui vient d'arriver sont regardées.
- Une sauvegarde relue n'est vérifiée que sur l'étagère, toutes les 30 secondes : un jeu ouvert sans sa sauvegarde n'en écrit aucune jusqu'à sa prochaine ouverture, l'alarme doit donc rester pendant la partie.
