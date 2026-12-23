# saves-5 — la marque « reprise jamais vue » devient durable

Base : console-build f53aeeeb. Cadrage : brief orchestrateur (task_dfa752ba7b8e). Rust seulement, aucune chaîne ni écran.
S1 : reprise retenue. S2 : reprise envoyée sur la carte, jamais vue par le jeu. S3 : ce que le jeu écrit ensuite.

## Tâches
- [x] Tests rouges sur la base : M1, M2, F1, F2, F3, F5, lecture en erreur
- [x] Marque posée partout où la carte gagne, effacée seulement une fois la copie faite et relue
- [x] Marque écrite dans l'abri (genre `unseen`) avec « plus vieille que la sauvegarde », relue après une coupure
- [x] Carte retirée ou lecture en erreur : jamais « rien de nouveau »
- [x] F4 : garde root du test du fichier illisible
- [ ] Relectures (reviewer, sécurité, erreurs silencieuses), suites complètes, PR, CI

## Décisions
- 2026-12-23 M1 tel qu'écrit (branche `outdated()` du nouvel essai) ne se reproduit pas : f53aeeeb pose déjà la marque (test `a_save_and_a_resume_state_sent_together_do_not_cost_the_state`, vert sur la base). Variante ouverte, corrigée : seule la sauvegarde est retenue, la carte reçoit sauvegarde et reprise.
- 2026-12-23 la marque est posée dans `give_way`, seul endroit où la carte gagne ; pour une sauvegarde, sur chaque cœur dont la reprise est là. Coût si c'est trop : une copie de plus dans `Backups/saves`, borné.
- 2026-12-23 effacée quand la copie se relit à l'identique, ou quand le jeu a vraiment lu cette reprise (`read_resume` Ok). `resume()` l'effaçait avant la lecture : partie repartie de zéro ou carte retirée au lancement.
- 2026-12-23 dans l'abri : genre `unseen`, sans contenu, un fichier par jeu et par cœur. Un slot plus ancien le met de côté comme abîmé, sans l'effacer (même choix que `aside-state`).
- 2026-12-23 au démarrage, une reprise plus vieille qu'une sauvegarde de l'abri est toujours copiée avant d'être mise de côté : elle a pu arriver console éteinte.
- 2026-12-23 `Saves` absent = carte retirée : chaque démarrage crée ce dossier (`root::ensure`) avant d'ouvrir l'abri.
- 2026-12-23 fenêtre qui reste : coupure entre l'arrivée de la sauvegarde sur la carte et l'écriture de l'abri qui suit ; la marque est là, pas « plus vieille » : S2 peut être chargée, la sauvegarde qu'elle remplace est alors copiée (`Backups/before-load`).
- 2026-12-23 vu, non corrigé [PRÉEXISTANT base] : reprise posée sur la carte pendant la partie sans rien de retenu, remplacée sans copie (F6) ; `Resume::Missing` garde une reprise retenue plus vieille que la sauvegarde.
