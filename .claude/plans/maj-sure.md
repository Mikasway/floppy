# maj-sure : une mise à jour ratée revient seule à la version précédente
Base : console-build 4b39ef5a. Faits : `maj-sure-recon.md`. Plan validé par l'orchestrateur (proposition 12).

- [x] Tests rouges : card/test-launch.sh, crates/slot/tests/update_trial.rs
- [x] card/System/launch_frontend.sh : copie, essai, retour, journal
- [x] crates/slot : fsync, versions, confirmation, version écartée
- [x] Relectures (2 rounds) : sécurité PASS×2 ; reviewer r1 FAIL (B1, M1) corrigé, r2 FAIL (N1 seul) corrigé avec test rouge puis vert, relu par l'orchestrateur : 1 majeur + 3 mineurs, corrigés avec test rouge puis vert
- [ ] Preuve sur console (accord orchestrateur)
- [ ] PR, CI verte

## Décisions
- 2026-12-22 Copie par renommage, pas par duplication : l'ancienne et la nouvelle version sont déjà toutes deux sur la carte, donc 0 octet et 0 recopie des 166 Mo (252 fichiers, v3.0.4). Seul launch_frontend.sh est dupliqué : BaseOS doit toujours le trouver. « Pas de place » ne concerne plus que ce fichier et la liste.
- 2026-12-22 Marqueur dans System.prev/ sur la carte, pas /data : il voyage avec la version qu'il juge (carte changée de console) et /data peut être un tmpfs de repli. Pas de copie = pas de marqueur = pas de retour.
- 2026-12-22 Confirmation : première image puis 10 s de boucle sans trou de plus de 4 s. Au-dessus du chien de garde (4 s), égale à la marque de chargement d'un jeu (10 s), sous la première recherche automatique (20 s).
- 2026-12-22 Copie gardée après confirmation : 166 Mo ; `stage` la supprime avant de préparer la suivante, donc jamais trois versions sur la carte.
- 2026-12-22 Trois lancements ratés sont laissés à la nouvelle version ; le retour se fait au lancement qui suit.
- 2026-12-22 Échange raté : l'ancienne version est remise entière tout de suite et la mise à jour sera reproposée, au lieu d'attendre dans System.new sur un System/ mélangé (relecture r1).
- 2026-12-22 Sortie voulue après la première image (extinction, redémarrage, relance, réparation, SIGTERM) = confirmée : sinon trois sessions courtes rejetteraient une version saine (relecture r1).
- 2026-12-22 Un lanceur que sh ne sait pas lire est refusé avant l'échange ; slot et launch_frontend.sh ne sont jamais purgés (relecture r1).
- 2026-12-22 Retour bloqué puis nouvelle mise à jour : la copie de la bonne version est réutilisée, jamais refaite sur un System/ à moitié rendu. Le marqueur passe à « back again » d'un seul renommage, au lieu d'être effacé avant `.saving` : une coupure entre les deux aurait perdu la copie.
- 2026-12-22 Lanceur illisible trouvé à la reprise d'une mise à jour coupée : retour à l'ancienne version par le bon lanceur, pas un simple rejet (System/ est déjà à moitié neuf).
