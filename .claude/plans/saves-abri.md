# Sauvegardes à l'abri hors de la carte (saves-abri), puis bornes (saves-bornes)

Base : console-build 3f8c2627. Plan validé par l'orchestrateur (task_a008d55699f0). Deux PR, la seconde part de la première. Merge par l'orchestrateur.

## État des lieux (base)
- `held_saves.rs` garde en mémoire ce que la carte refuse : sauvegardes, reprises, et sauvegardes qui ont cédé la place en attendant leur copie. Tout est perdu à l'extinction, à la réparation, au passage à PPSSPP et au redémarrage (T12).
- Hors de la carte, Floppy écrit déjà dans `/data`, partition ext4 de BaseOS (`slot-power/src/device.rs` : `slot-card.log`, résultat de réparation). Si son montage échoue, BaseOS y met un tmpfs, qui ne survit pas à l'extinction. Taille de la partition : inconnue ici.
- `Held.was` retient ce que la carte portait au moment de l'échec, inconnu si elle ne se lisait pas. Carte retirée : le dossier peut paraître vide, ce qui se lisait « pas de sauvegarde » et faisait céder la bonne au retour de la carte.
- `Session::boot` ouvre le jeu resté dans le slot avant `App::set_power` : l'abri doit être lu avant.
- L'alarme est un bandeau fixe au milieu de l'écran, avec une ligne « jeu.sav : cause ».

## PR 1 : saves-abri
- [x] `save_shelter.rs` : un fichier par sauvegarde en attente dans `/data/slot-saves`, empreinte vérifiée à la lecture
- [x] relu au démarrage, avant d'ouvrir un jeu
- [x] dernière sauvegarde connue de la carte retenue, pour une carte retirée
- [x] alarme : « ne pas éteindre » quand l'abri n'a pas pris la sauvegarde, « Sauvegarde manquante » quand il ne se relit pas
- [ ] rendus, relectures, CI

## PR 2 : saves-bornes
- [ ] borne de décompression RZIP
- [ ] purge de `Backups/sync`
- [ ] alarme de lecture tant que le défaut existe

## Décisions
- Qui gagne, sans se fier aux dates (FAT et horloge peu fiables) : l'abri retient l'empreinte de la sauvegarde que la carte portait quand l'écriture a échoué. Au démarrage, il n'écrit que si la carte porte encore exactement celle-là, ou aucune si elle n'en avait pas. Sinon celle de la carte reste et celle de l'abri va dans `Backups/saves`. Empreinte inconnue et sauvegarde présente : la carte gagne aussi. Coût si faux : la progression est dans la copie, pas dans le jeu.
- Carte reconnue par `Config/card-id.txt`, tiré au hasard au premier démarrage. Ce qui attend une autre carte reste à l'abri et une copie va une fois dans `Backups/saves` de la carte présente, au cas où l'autre soit morte ou reformatée.
- Identifiant perdu ou abîmé : la carte est reconnue si elle porte exactement la sauvegarde d'avant le refus ; sinon la copie va dans `Backups/saves` et l'alarme le dit. Identifiant illisible après trois essais : abri coupé, l'alarme dit de ne pas éteindre.
- Place : 16 Mio au plus, dont 12 pour les reprises, et 4 Mio laissés libres dans `/data`. Une reprise cède la place à une sauvegarde. Une sauvegarde ne part faute de place que si une carte en a déjà la copie.
- Usure : rien n'est écrit tant que la carte accepte les sauvegardes ; ensuite un fichier n'est réécrit que si son contenu change.
- Un fichier de l'abri ne s'efface que si la carte présente est bien celle du démarrage : un dossier de montage vide accepte aussi les écritures.
- Suppression ratée d'une copie déjà arrivée sur la carte : journal seulement, la règle ci-dessus la rend sans danger au démarrage suivant, et une copie identique n'est pas refaite dans `Backups/saves`.
- Relecture 1 : la réparation n'est plus proposée quand une sauvegarde n'existe qu'en mémoire (SELECT + START reste actif) ; une sauvegarde qui ne revient pas a son propre titre, « Sauvegarde manquante », affiché 15 secondes.
- Relecture 2 (dernière) : sécurité PASS, code et design FAIL sur de petits défauts, corrigés avec un test rouge chacun, sans troisième relecture : rien n'est effacé pour ce qui ne tiendra jamais ; l'identifiant neuf s'écrit sur la carte en dernier ; « dans Backups/saves » n'est dit que si la copie est faite ; « Sauvegarde manquante » passe avant l'alarme de carte, 15 secondes.
- Une reprise seule en mémoire cache aussi l'invitation à réparer : les deux messages ensemble se contredisent, et SELECT + START marche toujours. Coût si faux : le joueur ne voit pas qu'il peut réparer tant que l'abri ne prend rien.
