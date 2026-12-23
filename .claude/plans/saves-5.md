# saves-5 — la marque « reprise jamais vue » devient durable

Base : console-build f53aeeeb. Cadrage : brief orchestrateur (task_dfa752ba7b8e). Rust seulement, aucune chaîne ni écran.
S1 : reprise retenue. S2 : reprise envoyée sur la carte, jamais vue par le jeu. S3 : ce que le jeu écrit ensuite.

## Tâches
- [x] Tests rouges sur la base : M1, M2, F1, F2, F3, F5, lecture en erreur
- [x] Marque posée partout où la carte gagne, effacée seulement une fois la copie faite et relue
- [x] Marque écrite dans l'abri (genre `unseen`) avec « plus vieille que la sauvegarde », relue après une coupure
- [x] Carte retirée ou lecture en erreur : jamais « rien de nouveau »
- [x] F4 : garde root du test du fichier illisible
- [x] Relectures (reviewer, sécurité, erreurs silencieuses), 2 tours
- [x] Suites complètes, PR 75 (résultats dans le retour au pilote)

## Décisions
- 2026-12-23 M1 tel qu'écrit (branche `outdated()` du nouvel essai) ne se reproduit pas : f53aeeeb pose déjà la marque (test `a_save_and_a_resume_state_sent_together_do_not_cost_the_state`, vert sur la base). Variante ouverte, corrigée : seule la sauvegarde est retenue, la carte reçoit sauvegarde et reprise.
- 2026-12-23 la marque est posée dans `give_way`, seul endroit où la carte gagne ; pour une sauvegarde, sur chaque cœur de la console du jeu, la reprise pouvant être encore en route. Coût si c'est trop : une copie de plus dans `Backups/saves`, borné.
- 2026-12-23 effacée quand la copie se relit à l'identique, ou quand le jeu a vraiment lu cette reprise (`read_resume` Ok). `resume()` l'effaçait avant la lecture : partie repartie de zéro ou carte retirée au lancement.
- 2026-12-23 dans l'abri : genre `unseen`, sans contenu, un fichier `.unseen` par jeu et par cœur. Un slot plus ancien ne lit que les `.save` : il laisse ces fichiers tranquilles.
- 2026-12-23 au démarrage, une reprise plus vieille qu'une sauvegarde de l'abri est toujours copiée avant d'être mise de côté : elle a pu arriver console éteinte.
- 2026-12-23 `Saves` absent = carte retirée : chaque démarrage crée ce dossier (`root::ensure`) avant d'ouvrir l'abri.
- 2026-12-23 fenêtre qui reste : coupure entre l'arrivée de la sauvegarde sur la carte et l'écriture de la marque, tout de suite après ; S2 peut alors être chargée, rien n'est perdu.
- 2026-12-23 vu, non corrigé [PRÉEXISTANT base] : reprise posée sur la carte pendant la partie sans rien de retenu, remplacée sans copie (F6) ; `Resume::Missing` garde une reprise retenue plus vieille que la sauvegarde.
- 2026-12-23 round 1 : 0 bloquant. Reviewer FAIL (3 majeurs), sécurité FAIL (5 mineurs), erreurs silencieuses 1 majeur et 7 mineurs. Corrigés avec tests rouges d'abord :
  - carte retirée dont le dossier de montage accepte les écritures : le montage est relu, plus rien n'y est écrit et rien n'y est cru absent. Vaut seulement si une carte était montée au démarrage ;
  - une marque ne fait céder la place à personne dans l'abri ; abîmée, elle s'en va sans alarme ; sans identité de carte, elle sert quand même ;
  - reprise refusée par le cœur et laissée sur la carte : marquée de nouveau ;
  - marque « plus vieille » écrite avant la copie, pas après ; une reprise envoyée pendant l'ouverture du jeu n'est pas celle qu'il a lue ;
  - copie relue différente : retirée, erreur dite.
- 2026-12-23 non retenus : marques d'autres cartes non comptées (quelques centaines d'octets, un fichier par jeu et par cœur) ; copie d'une grosse reprise au démarrage (demandée par la règle de copie).
- 2026-12-23 [PRÉEXISTANT base] à signaler : la synchro met une reprise dans `resume-before.state` sans copie (`sync/files.rs`, `retire_resumes`) ; `forget_resume` oublie une reprise retenue sans copie (partie liée gpSP) ; `Resume::Keep` oublie la reprise retenue de la partie en cours quand rien n'a été envoyé ; `.sav` illisible ni copiable ni déplaçable remplacée quand même ; `read_resume` sans borne ; fichiers de plus de 256 Mio déplacés sans purge.
- 2026-12-23 round 2 : 0 bloquant, 1 majeur (N1, ouvert par le round 1), mineurs. Remonté au pilote, réponse : corriger, sans 3e relecture ici ; il fait relire `ef3d5ddf..tête`. Corrigés avec tests rouges d'abord :
  - N1 : une copie n'est supprimée que si elle vient d'être faite, se lit et diffère. Erreur de lecture : elle reste ;
  - carte sortie : ce qui traîne dans le dossier de montage n'est plus pris pour la carte ;
  - coupure pendant la copie quand le jeu écrit sa reprise : la marque est notée avant ;
  - marque illisible : ni alarme ni place prise à une sauvegarde abîmée ; impossible à renommer : ne ferme plus l'abri ; carte sans identité : la marque impose la copie, pas le retrait.
- 2026-12-23 limites : carte échangée contre une autre pendant la partie (seul le montage est relu, pas l'identité) ; aucune carte vue au démarrage : un retrait n'est pas remarqué ; retrait entre le contrôle et l'écriture.

## Tour 3 borné (relecture du pilote de ef3d5ddf..76ecd1ff)
Chaque correctif a eu son test rouge d'abord. Base c7e6a115 déjà intégrée (1df3a5a6).
- [x] m1 `Shelter::keep` : un `.unseen` gardé sous son ancien nom reste tant que la marque du même jeu et du même cœur n'est pas écrite. Test : `a_state_to_copy_that_keeps_its_old_name_closes_nothing`.
- [x] m2 marque illisible : alarme « copy unreadable », nom gardé à part, fichier réécrit ou retiré au `keep()` suivant. Test : `a_state_to_copy_that_does_not_read_is_said_once`.
- [x] m3 carte sans identité ou contestée : décision du pilote, `ahead` appliqué une fois, puis la marque est réécrite sans lui (`Shelter::no_longer_ahead`). Réécrite seulement quand la vieille reprise est mise de côté ou remplacée : copie refusée ou coupure, elle reste « trop vieille » au démarrage suivant. Tests : `a_game_goes_on_from_its_own_state_at_each_start` (l'ancien `temp_`), `a_card_that_cannot_say_which_it_is_keeps_its_state_to_copy`, `a_state_too_old_left_on_a_card_with_no_identity_is_so_at_the_next_start`, `a_cut_at_one_game_does_not_forget_that_anothers_state_is_too_old`.
- [x] m4 `Unread::over` : carte sortie, l'alarme reste. Test : `a_file_in_the_folder_a_card_was_mounted_on_does_not_end_its_alarm`.

Limites connues, non corrigées :
- m1 : le fichier gardé porte l'ancienne identité de carte. Coupure avant sa réécriture : le démarrage suivant le prend pour celui d'une autre carte et ne l'écoute pas.
- m2 : sans identité de carte, rien n'est retiré de l'abri : une marque illisible est redite à chaque démarrage. Une marque illisible d'une autre carte est retirée aussi, rien ne dit à qui elle est.

À inscrire, sans corriger (relecture du pilote) :
- P1 `save_backup.rs` 34 et 183, `or_undone` : sous Linux, une copie neuve est supprimée quand `syncfs` signale une erreur. Piste : l'écarter sous un autre nom.
- Copies sans borne si chaque copie neuve ne se relit jamais (`save_backup.rs` 82, `held_saves.rs` 226-227).
- Original qui rend d'autres octets sans erreur à la seconde lecture (`save_backup.rs` 80) : comparer à l'empreinte de `read_state`.
