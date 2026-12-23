# saves-4 — copies d'avant partie liée, reprise retenue, tests sensibles à la charge

Base : console-build 067ac502. Cadrage : brief orchestrateur (task_661b84ac823c). Rust seulement, aucun écran ni réglage.

## Tâches
- [x] Tests rouges sur la base (`server_copies` 1, `link_save` 1, `held_saves` 3, `save_shelter` 1)
- [x] 1. Origine `link` (`Backups/link`) listée et rendue ; bornes communes et copie identique non refaite
- [x] 2. Reprise retenue : jamais écrite sur une reprise arrivée entre-temps, copiée dans `Backups/saves`
- [x] 3. Trois tests rendus déterministes
- [x] Tour 3 borné : M1, M2, M3, m1 de la relecture du pilote
- [x] Preuve sous charge, relectures, suite complète, PR, CI

## Décisions
- 2026-12-23 « arrivée entre-temps » se juge au contenu : la reprise de la carte n'est plus celle qu'elle avait au refus. Celle de la carte gagne (elle a été choisie après), la retenue est copiée. Copie refusée : la retenue reste, rien n'est écrit.
- 2026-12-23 état de la carte inconnu au refus (illisible, carte retirée) : rien ne dit laquelle est la plus récente. Celle de la carte est copiée, puis la retenue est écrite, comme pour les sauvegardes.
- 2026-12-23 l'empreinte de la reprise refusée suit dans l'abri, comme un mot de la ligne `ahead` : une version plus ancienne de slot l'ignore au lieu de croire le fichier abîmé.
- 2026-12-23 `Backups/link` n'avait aucune borne : il prend celles des autres (10 plus récentes et la première de chacun des 10 derniers jours).
- 2026-12-23 les tests rouges sous charge ne cachent pas de défaut du produit : `Session` attend déjà la fin de l'écriture d'éjection avant de remettre un jeu.
- 2026-12-23 round 1 : reviewer FAIL (1 bloquant, 3 majeurs, 1 mineur), sécurité FAIL (2 mineurs), corrigés avec tests rouges sans le correctif : une carte retirée ne dit rien de sa reprise (l'ancienne gagnait à son retour) ; une reprise qui a cédé attend sa copie à part, dans l'abri aussi, et l'écriture suivante ne la fait plus disparaître ; l'écriture suivante copie d'abord une reprise de la carte que le jeu n'a pas vue ; au démarrage, elle est comparée avant d'être mise de côté ; un fichier de plus de 256 Mio n'est jamais lu : s'il doit laisser sa place, il est déplacé dans `Backups/saves`.
- 2026-12-23 une reprise qui cède ne donne pas de message : la sauvegarde, elle, est sur la carte, et la copie est dans la liste de la page. L'annonce existante parle d'une sauvegarde et serait fausse.
- 2026-12-23 round 2 : sécurité PASS, reviewer FAIL (0 bloquant, 2 majeurs, 3 mineurs), corrigés avec tests, sans relecture (2 tours maximum) : une reprise retenue faute de copie garde sa sauvegarde de référence après un redémarrage ; une reprise arrivée entre-temps et jamais vue par le jeu est copiée aussi quand la nouvelle tentative est passée avant l'écriture ; au démarrage, une reprise d'âge inconnu est copiée et non mise de côté.
- 2026-12-23 au lot suivant [PRÉEXISTANT base] : `StateRing::read_resume` lit un fichier de n'importe quelle taille au lancement ; une reprise posée sur la carte pendant la partie, sans que rien n'ait été retenu, est remplacée sans copie.
- 2026-12-23 un slot plus ancien ne connaît pas le genre `aside-state` de l'abri : il met ce fichier de côté comme abîmé, sans l'effacer.
- 2026-12-23 `home_wifi_waits_while_the_card_joins_early` a rougi sous la même charge : corrigé aussi, dans le test seul.
- 2026-12-23 suite complète sur 950c20e8 : slot 2669 verts, slot-ui 725, slot-store 382, 0 rouge. Pendant une compilation : `at_most_two` et `landed_late` 10 sur 10, `a_vanished_host` et `home_wifi_waits` 20 sur 20.
- 2026-12-23 vu une fois sur 16 avec quatre exemplaires du binaire à la fois : `link_invites::join_listens_then_joins_the_matching_host`, non traité.
- 2026-12-23 tour 3 (relecture de 950c20e8 par le pilote), quatre points reproduits par des tests rouges puis corrigés : sauvegarde et reprise envoyées ensemble (M1) ; sauvegarde faite dans le jeu pendant que la reprise de la carte attend sa copie (M2) ; reprise de la carte illisible à la nouvelle tentative (M3) ; fichier de plus de 256 Mio, jamais « arrivé », toujours déplacé (m1).
- 2026-12-23 M2, écart avec la piste : copie refusée, la reprise retenue n'est pas gardée comme reprise à écrire, car elle est plus vieille que la sauvegarde et la défaisait à la nouvelle tentative. Elle attend sa copie vers `Backups/saves` ; celle de la carte reste en place jusqu'à l'écriture suivante, qui la copie d'abord.
- 2026-12-23 la même protection vaut quand le cœur ne donne pas d'état (`Resume::Missing`), qui mène au même retrait.
- 2026-12-23 au lot suivant : `set_aside` de `write` après la libération de `exclusive()` ; `read_resume` sans borne (lancement, `Unread::over`, abri) ; `move_away` sans `sync_dir` ; `.sav` géant copié en entier.

## API (remplace celle de saves-3.md)
- `GET /api/games/<TAG>/<id>/copies` (`rom=` facultatif, vérifié s'il est là) : `{"copies":[…],"complete":bool}`, plus récentes d'abord. Copie : `id`, `kind` (`save` ou `state`), `origin`, `file`, `time` (secondes unix), `size` ; pour un état, aussi `coreId`, `core`, `stamp`.
- `origin` : `web` (avant un envoi de la page), `load` (avant un ancien état chargé), `link` (avant partie liée, **nouveau**), `restore` (avant une copie rendue), `console` (mise de côté par la console), `sync` (avant la synchro). Une valeur inconnue doit s'afficher sans planter.
- `console` peut maintenant contenir une reprise (`kind` `state`, `stamp` `resume`).
- `POST /api/games/<TAG>/<id>/copies?id=<id>&rom=<fichier du jeu>` : `{"ok":true,"changed":bool,"resumeCores":[…]}`. Refus inchangés : 400 `rom param required` ou `id param required`, 404 `copy not found`, 409 `the game at that id has changed` ou `the game is running`, 413, 500 et 507 quand la copie préalable est impossible.
