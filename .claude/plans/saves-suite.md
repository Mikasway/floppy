# saves-suite

Petite suite de la PR 53, demandée par la relecture finale. Aucun écran ni réglage.

- [x] Le test de l'alarme de lecture attend la fin de la relecture au lieu d'une durée (`App::finish_reading`), son voisin aussi.
- [x] Abri : si un seul fichier de la carte ne peut pas recevoir l'identifiant neuf, ceux qui l'ont déjà reçu quittent aussi l'abri une fois leur sauvegarde revenue sur la carte.
- [x] Abri : une sauvegarde qui grossit a besoin de sa place avant de faire céder les autres cartes.
- [x] Abri : une copie déjà présente dans `Backups/saves` n'est pas annoncée une seconde fois.
- [x] `/proc/mounts` : espaces et caractères échappés décodés, lecture testée sur un texte au format de Linux.
- [ ] Relecture (un tour), CI

## Décisions
- Ne pas redire une copie déjà faite : le repère est la copie elle-même, puisque la carte n'a pas d'identifiant à noter. Coût si faux : console éteinte dans les 15 secondes qui suivent la copie, le joueur ne l'apprend pas, mais la copie est là.
