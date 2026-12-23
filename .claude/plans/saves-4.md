# saves-4 — copies d'avant partie liée, reprise retenue, tests sensibles à la charge

Base : console-build 067ac502. Cadrage : brief orchestrateur (task_661b84ac823c). Rust seulement, aucun écran ni réglage.

## Tâches
- [x] Tests rouges sur la base (`server_copies` 1, `link_save` 1, `held_saves` 3, `save_shelter` 1)
- [x] 1. Origine `link` (`Backups/link`) listée et rendue ; bornes communes et copie identique non refaite
- [x] 2. Reprise retenue : jamais écrite sur une reprise arrivée entre-temps, copiée dans `Backups/saves`
- [x] 3. Trois tests rendus déterministes
- [ ] Preuve sous charge, relectures, suite complète, PR, CI

## Décisions
- 2026-12-23 « arrivée entre-temps » se juge au contenu : la reprise de la carte n'est plus celle qu'elle avait au refus. Celle de la carte gagne (elle a été choisie après), la retenue est copiée. Copie refusée : la retenue reste, rien n'est écrit.
- 2026-12-23 état de la carte inconnu au refus (illisible, carte retirée) : rien ne dit laquelle est la plus récente. Celle de la carte est copiée, puis la retenue est écrite, comme pour les sauvegardes.
- 2026-12-23 l'empreinte de la reprise refusée suit dans l'abri, comme un mot de la ligne `ahead` : une version plus ancienne de slot l'ignore au lieu de croire le fichier abîmé.
- 2026-12-23 `Backups/link` n'avait aucune borne : il prend celles des autres (10 plus récentes et la première de chacun des 10 derniers jours).
- 2026-12-23 les tests rouges sous charge ne cachent pas de défaut du produit : `Session` attend déjà la fin de l'écriture d'éjection avant de remettre un jeu.

## API (remplace celle de saves-3.md)
- `GET /api/games/<TAG>/<id>/copies` (`rom=` facultatif, vérifié s'il est là) : `{"copies":[…],"complete":bool}`, plus récentes d'abord. Copie : `id`, `kind` (`save` ou `state`), `origin`, `file`, `time` (secondes unix), `size` ; pour un état, aussi `coreId`, `core`, `stamp`.
- `origin` : `web` (avant un envoi de la page), `load` (avant un ancien état chargé), `link` (avant partie liée, **nouveau**), `restore` (avant une copie rendue), `console` (mise de côté par la console), `sync` (avant la synchro). Une valeur inconnue doit s'afficher sans planter.
- `console` peut maintenant contenir une reprise (`kind` `state`, `stamp` `resume`).
- `POST /api/games/<TAG>/<id>/copies?id=<id>&rom=<fichier du jeu>` : `{"ok":true,"changed":bool,"resumeCores":[…]}`. Refus inchangés : 400 `rom param required` ou `id param required`, 404 `copy not found`, 409 `the game at that id has changed` ou `the game is running`, 413, 500 et 507 quand la copie préalable est impossible.
