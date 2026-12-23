# saves-3 — aucune progression remplacée sans copie récupérable

Base : console-build 3273e689. Cadrage : brief orchestrateur (task_9ef046a19f00), plan déjà validé. Rust seulement (`crates/`), aucun écran ni réglage.

## Tâches
- [x] Tests rouges sur la base (`server_copies`, `old_state`, `save_shelter`)
- [x] 1. Copie avant écrasement par le web, au seul point de passage des envois (`server/transfer.rs::finish`) → `Backups/web`
- [x] 2. Progression gardée quand un état chargé fait revenir une sauvegarde plus ancienne → `Backups/before-load`
- [x] 3. API : lister et rendre une copie (`server/copies.rs`), version remplacée gardée dans `Backups/restore`
- [x] 4. Abri : deux cartes parties de la même sauvegarde, l'une sans identifiant
- [x] Intégration de la base après les PR 61 et 63 (`rom=` obligatoire en écriture), suite complète, CI
- [x] Vérifs complètes, silent-failure-hunter, reviewer + security-reviewer, PR, CI

## Décisions
- 2026-12-23 « plus ancien » se juge au contenu et non à la date : l'horloge et les dates d'une carte copiée depuis un PC mentent. L'émulateur compare la sauvegarde du jeu avant et après le chargement ; si elle change, celle d'avant est copiée juste avant la première écriture par-dessus. Coût si faux : une copie de trop, bornée.
- 2026-12-23 un dossier par origine sous `Backups/` (`saves`, `sync` existants, `web`, `before-load`, `restore`) : le dossier EST l'origine, rien d'autre à écrire.
- 2026-12-23 trous réels laissés par la PR 56 : (a) une reprise plus ancienne que la sauvegarde (envoyée par la page, copiée d'un PC) la remplaçait au premier enregistrement, sans copie ; (b) `before-load` ne garde qu'un instant : deux chargements espacés de plus de 30 s perdaient la progression. Couvert par la PR 56 et non refait : l'instant exact d'avant UN chargement.
- 2026-12-23 abri : quand deux versions différentes peuvent être celle de la carte sans identifiant, aucune n'est choisie : toutes deux vont dans `Backups/saves` et restent dans l'abri pour leur carte. Coût si faux : la bonne ne revient pas seule, le message existant le dit.
- 2026-12-23 rendre une sauvegarde met de côté la reprise du jeu (comme la synchro), copiée d'abord dans `Backups/restore` : sinon la reprise la défait au lancement suivant.
- 2026-12-23 `Backups/web` ne reçoit jamais `Saves/RetroAchievements` (jeton de compte).
- 2026-12-23 une copie identique déjà présente dans la même origine n'est pas refaite : aller et retour entre deux versions ne chasse pas les autres.
- 2026-12-23 limites : renommer un jeu ne renomme pas ses copies ; l'état « Avant chargement » de l'album n'est pas listé (il se charge depuis la console) ; une reprise contestée dont la copie échoue reste dans l'abri mais y cède sa place comme les autres reprises.
- 2026-12-23 chasse aux échecs silencieux (opus, 0 bloquant, 5 majeurs, 5 mineurs), corrigés : progression non copiée gardée dans l'abri et dite (1), rembobinage (2), synchro qui prenait une carte muette pour une carte sans sauvegarde (4), copie dite faite sans vérifier `syncfs` (5), copie réutilisée redatée (6), copies répétées (7), progression confiée à `HeldSaves` avant le fil d'écriture (8), verrou de `copy_aside` (10).
- 2026-12-23 laissés au lot suivant [PRÉEXISTANT base] : (3) sauvegarde arrivée par synchro pendant la partie, écrasée sans copie locale (elle reste sur l'autre console) ; (9) `resume-before.state` ne garde que la dernière reprise mise de côté.
- 2026-12-23 round 1 : reviewer FAIL (2 majeurs, 2 mineurs), sécurité FAIL (4 mineurs, aucun sans le PIN), corrigés avec tests : la première copie d'un jour n'est jamais redatée ; une copie rendue va au fichier que le jeu lit (`.sav`, sinon `.srm`) ; une progression quittée pendant son écriture est retenue pour l'écriture suivante ; noms courts vfat refusés ; fichier de plus de 256 Mio jamais copié ni remplacé (413) ; purge des fichiers de plus de 64 Mio et des noms `DATA.1` ; place vérifiée avant de rendre ; date de fin des temps ; jeu resté « en place » après une éjection refusée puis réussie.
- 2026-12-23 non corrigé, assumé : remplacer une sauvegarde par un fichier vide suspend la purge jusqu'au remplacement suivant (règle existante : rien ne part tant que la carte n'a pas de sauvegarde).
- 2026-12-23 round 2 : reviewer FAIL (0 bloquant, 0 majeur, 4 mineurs), sécurité FAIL (2 mineurs, dont un commun), tous corrigés, sans relecture : une copie que la carte signale non écrite est retirée (la nouvelle tentative la croyait bonne) ; un état appelé par un alias vfat (`RESUME~1.STA`) est jugé sur le nom listé ; la limite de 256 Mio vaut aussi pour rendre une copie ; la place demandée pour rendre un état ne compte plus les reprises ; le serveur attend l'écriture d'éjection avant de s'ouvrir (sans test : l'ouverture passe par l'écran).
- 2026-12-23 relecture ciblée de d6542f2c : code PASS, sécurité PASS.
- 2026-12-23 base 949c1b6f fusionnée (PR 61 et 63) sans conflit ni changement de code. Suite complète : slot 2648 verts, 2 rouges sous charge et verts seuls (`held_saves` 12 fois sur 12, `server_carts` 5 sur 5), slot-ui 725, slot-store 382.
- 2026-12-23 au lot suivant : la PR 61 range la sauvegarde d'avant une partie liée dans `Backups/link`, que la liste des copies ne montre pas ; une reprise retenue après un refus de la carte est réécrite sur un `resume.state` envoyé entre-temps par la page, sans copie.

## API
- `GET /api/games/<TAG>/<id>/copies` : liste les copies (`rom=` facultatif, vérifié s'il est là).
- `POST /api/games/<TAG>/<id>/copies?id=<id>&rom=<fichier du jeu>` : rend une copie. `rom=` vient de la garde commune de la PR 63 : absent, 400 `rom param required` ; d'un autre jeu ou place disparue, 409 `the game at that id has changed`. Les autres refus : 400 `id param required`, 404 `copy not found`, 409 `the game is running`, 413, 500 et 507 quand la copie préalable est impossible.
