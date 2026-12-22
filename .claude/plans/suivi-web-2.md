# suivi-web-2 — suite des PR 49, 51, 54 et 55 (page de l'accès web)

Base : console-build 93c04bdd. Branche : claude/suivi-web-2-7c3e. Plan validé par le propriétaire (GO), lot dispatché par l'orchestrateur.

## Tâches
- [x] 1. Bouton « Diagnostic » dans l'onglet Outils (DiagnosticReport.vue), refus ou console injoignable dits sur place.
- [x] 2. Lecture refusée : BrowseView (liste et choix du dossier de déplacement), FileManagerView (ReadError.vue, bouton Réessayer).
- [x] 3. X-Frame-Options: DENY sur la page (server/mod.rs), test rouge avant dans tests/server_http.rs.
- [x] 4. redirect=/?x : lib/redirect.ts, retour à l'accueil.
- [x] 5. Renommage d'un jeu : raison affichée (GamesTab, GameDetailView).
- [x] 6. Onglet de ressources : la liste reste, l'erreur est à côté.
- [x] 7. Cases du PIN nommées. 8. Pas de secousse avec prefers-reduced-motion.
- [x] 9. PIN gardé + console occupée : bouton Réessayer, le PIN du lien reste en réserve.
- [x] Captures, mesures.txt, relues. ecc-typescript-reviewer et round 1 faits.
- [ ] PR vers console-build, CI verte, worker_done.

## Décisions
- 2026-12-22 texte du diagnostic : le rapport cite des noms de jeux (il le dit lui-même), donc la page dit « ni mot de passe, ni nom d'utilisateur ou de réseau, seulement des noms de jeux » et pas « aucun nom » — sinon la phrase serait fausse.
- 2026-12-22 diagnostic : console injoignable dite sur place, sans partir vers la page de connexion, sinon le clic resterait sans réponse visible.
- 2026-12-22 pas de CSP existante : seulement X-Frame-Options.
- 2026-12-22 PIN du lien envoyé pendant que la console est occupée : il reste affiché, prêt à être renvoyé (même défaut que le point 9).
- 2026-12-22 hors lot : files.rs `list` répond une liste vide quand la carte ne peut pas lire un dossier (read_dir en erreur) ; la page ne peut pas le savoir, correctif côté Rust.
- 2026-12-23 ecc-typescript-reviewer : 5 mineurs, tous corrigés (BIOS et logo : une relecture ratée après un envoi réussi n'est plus dite « échec de l'envoi » ; Réessayer reste après un PIN tapé sans réponse ; course dans le choix du dossier de déplacement ; erreur de blob non attribuée au Wi-Fi ; « à relire » dans le texte du diagnostic).
- 2026-12-23 round 1 : sécurité PASS (1 mineur), reviewer FAIL (2 mineurs), design FAIL (1 bloquant, 3 majeurs, 2 mineurs). Tous corrigés : Réessayer renvoie le PIN tapé et resté sans réponse (pinToResend) ; un second appui n'envoie pas le PIN du lien ; un fichier supprimé quitte la liste même si la relecture échoue ; Réessayer dans le choix du dossier de déplacement et sur la liste des jeux (avec la raison) ; focus rendu au bouton ; texte du diagnostic exact ; garde de course dans l'onglet des cadres.
- 2026-12-23 [PRÉEXISTANT base], à arbitrer : GameDetailView `onRenameGame` relit le jeu avec son ancien id, qui est sa place dans la liste triée ; après un renommage réussi qui change l'ordre, la page montre un AUTRE jeu et les actions suivantes portent sur lui.
- 2026-12-23 round 2 (c2ed95ec) : sécurité PASS ; reviewer FAIL (3 mineurs), design FAIL (1 majeur, le même que R2-3). Corrigés après coup, NON relus (2 rounds atteints), rejoués dans le navigateur : fichier renommé gardé sous son nouveau nom quand la relecture échoue ; Réessayer retombe sur le PIN gardé resté sans réponse, ou disparaît, quand le PIN tapé est modifié ; focus rendu au bouton de la bonne liste.
- 2026-12-23 [PRÉEXISTANT base] non prouvé : ResourceTab `deleteSelected` relit `props.tag` à chaque fichier ; changer de console pendant une suppression multiple viserait l'autre dossier.
