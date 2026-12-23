# saves-5 — la marque « reprise jamais vue » devient durable

Base : console-build f53aeeeb. Cadrage : brief orchestrateur (task_dfa752ba7b8e). Rust seulement, aucune chaîne ni écran.
S1 : reprise retenue. S2 : reprise envoyée sur la carte, jamais vue par le jeu. S3 : ce que le jeu écrit ensuite.

## Tâches
- [ ] Tests rouges sur la base : M1, M2, F1, F2, F3, F5, lecture en erreur
- [ ] Marque posée partout où la carte gagne, effacée seulement une fois la copie faite et relue
- [ ] Marque écrite dans l'abri (genre `unseen`) avec « plus vieille que la sauvegarde », relue après une coupure
- [ ] Carte retirée ou lecture en erreur : jamais « rien de nouveau »
- [ ] F4 : garde root du test du fichier illisible
- [ ] Relectures (reviewer, sécurité, erreurs silencieuses), suites complètes, PR, CI

## Décisions
