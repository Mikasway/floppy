# saves-bornes

Seconde PR du lot, partie de la tête de saves-abri (PR 50). Trois points, aucun écran ni réglage.

- [x] `.sav` compressé (RZIP) reçu d'ailleurs : 16 Mio au plus une fois décompressé, 4096 morceaux au plus, fichier lu jusqu'à 64 Mio. Au-delà, erreur de lecture : le jeu s'ouvre sans la sauvegarde, n'écrit rien par-dessus et l'alarme le dit. (`rzip.rs`)
- [x] `Backups/sync` : après l'arrivée d'une sauvegarde, ses copies au-delà des 10 plus récentes partent. (`backup_purge.rs`)
- [x] Alarme de lecture : nomme le fichier, reste tant qu'il ne se relit pas, s'éteint ensuite. (`held_saves.rs`)
- [x] Tests rouges avant, verts après (`tests/save_bounds.rs`)
- [x] Relectures (2 tours), CI

## Suites de l'abri (demandées à la relecture de la PR 50)
- [x] Renommage raté : l'identifiant neuf n'est pas écrit sur la carte, le démarrage suivant la reconnaît encore par sa sauvegarde.
- [x] Toute sauvegarde de l'abri qui finit dans `Backups/saves` au lieu de revenir est dite (« Sauvegarde manquante »).
- [x] Sans carte montée, l'abri n'est ni lu, ni déplacé, ni marqué. Carte montée : le montage le plus proche de la racine dans `/proc/mounts` est un périphérique `/dev/` autre que celui du système (`/`).
- [x] `/data` pleine : rien n'est effacé si la place gagnée ne suffit pas.

## Décisions
- Purge par sauvegarde : les 10 copies les plus récentes, plus la première de chacun des 10 derniers jours où elle a changé. La première du jour est la version d'avant : une console déréglée qui envoie sans fin ne la chasse pas. Coût si faux : jusqu'à 20 copies par fichier restent.
- L'ordre des copies ne dépend plus de l'horloge : une copie neuve se range toujours après les autres, quitte à porter leur date.
- Rien n'est effacé si la sauvegarde de la carte ne se lit pas, ni la dernière copie connue qui ne soit pas vide. Un dossier de `Backups/sync` qui n'est pas une date n'est jamais touché.
- Un fichier illisible est relu toutes les 30 secondes sur un fil que rien n'attend, sauf celui du jeu en place : ouvert sans sa sauvegarde, il n'en écrit aucune jusqu'à sa prochaine ouverture, l'alarme doit donc rester.
- Un fichier illisible que quelqu'un efface éteint l'alarme : il n'y a plus de défaut à lire.
- Coût accepté : un parcours des dossiers de jours par sauvegarde remplacée.
- Seule la première copie du jour échappe au nombre : si une bonne synchro a déjà eu lieu dans la journée, dix envois fautifs laissent la version du matin, pas la toute dernière. Même limite tant que les copies s'ajoutent à un dossier daté du futur.
- `/data` pleine et identifiant de carte perdu : l'abri ne prend rien pendant cette session, l'alarme dit « ne pas éteindre ».
