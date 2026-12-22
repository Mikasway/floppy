# Lot diagnostic — rapport exportable (proposition 35)

Base console-build bdc48d53. Branche claude/diagnostic-35ad. Plan validé par l'orchestrateur (GO du propriétaire).

## État des lieux
- Aucun diagnostic exportable n'existe. Il faut SSH et lire `Logs/`.
- Journaux sur la carte, tous dans `Logs/` :
  - `slot.log` (sortie de Floppy, lancement en cours), `slot.log.1` (lancement précédent)
  - `slot-session.log` (+ `.1`) : lignes datées du lanceur (mise à jour, moteur externe)
  - `slot-update.log` : copie de `slot.log` gardée au moment d'une mise à jour
  - `external.log` : sortie du moteur externe (PPSSPP autonome)
  - `slot-card.log` : alarmes de carte (lecture seule, écriture ratée)
  - `crash/cores.log` et `crash/slot-*.log` : plantages
  - `ssh.log`, `input-trace.log`, `ags-shutdown-trace.log` : non lus par le rapport
- Secrets sur la carte : `Config/wifi.conf` (nom en hexa, mot de passe), `Config/romm.conf` (serveur, port, jeton, identifiants d'appareil), `Config/sync.conf` (identifiant, secret de groupe, noms des consoles liées), `Config/retroachievements.toml` (nom, jeton, mot de passe), `/run/baseos.conf` (mot de passe SSH). Pas de clé ScreenScraper sur la console.
- Le code du serveur web vit dans la mémoire de la porte (`gate.rs`) ; il n'est écrit dans aucun journal.

## Tâches
- [x] `crates/slot/src/diagnostic_mask.rs` : masquage, testable seul (`tests/diagnostic_mask.rs`)
- [x] `crates/slot/src/diagnostic.rs` : rapport pur à partir de faits (`tests/diagnostic.rs`)
- [x] `crates/slot/src/server/diagnostic.rs` : collecte sur la carte + route `GET /api/diagnostic` (derrière la porte), `Reply::Text`
- [x] `tests/server_diagnostic.rs` : 401 sans code, rapport avec code, secrets absents
- [x] exemple `art-work/diagnostic/exemple.txt` relu ligne à ligne
- [x] relectures reviewer + security-reviewer (« chercher ce qui fuit »)
- [ ] PR vers console-build, CI verte

## Hors périmètre
web/ (bouton), écran console, envoi automatique, rotation des journaux.

## Décisions
- 2026-12-22 rapport en français seul — il est lu par le propriétaire, pas par la console — si faux : libellés à traduire, un fichier.
- 2026-12-22 noms de jeux gardés (annoncé en tête du rapport) — sans eux « dernier lancement raté » ne sert à rien — si faux : masquer le segment après Roms/.
- 2026-12-22 toute valeur de Config/*.conf|*.toml est un secret connu, sans liste de clés — une clé ajoutée plus tard est couverte d'office — coût : une valeur banale d'un futur .conf trouerait des lignes de journaux.
- 2026-12-22 valeurs de moins de 3 caractères et nombres de moins de 5 chiffres non masqués par valeur — le trou désignerait la valeur — reste le filet des formes (clé=valeur).
- 2026-12-22 round 1 : reviewer FAIL (test du PIN), security FAIL (pseudos Bluetooth, trous dans le texte fixe) — corrigés en b46cd963 : seul le texte venu des journaux passe au masque, code de la requête masqué, pseudos, IPv6, formes échappées, plafonds.
- 2026-12-22 non traités, assumés : HEAD fabrique le rapport entier ; « état : connecté » presque toujours vrai puisque la demande arrive par le réseau ; un jeu en cours de chargement serait classé raté.
- 2026-12-22 round 2 : reviewer FAIL (valeurs par défaut de ppsspp.ini prises pour des secrets), security FAIL (une valeur connue avalait la clé `nickname`, le pseudo voisin sortait) — corrigés avec tests, NON relus (2 rounds atteints) : à trancher par l'orchestrateur.
- 2026-12-22 assumé : un code d'accès égal à un nombre courant (2026) se devine par son trou — code tiré au hasard et changé à chaque ouverture.
- 2026-12-22 `pass` reste une clé forte : `slot: ds pass: <erreur>` perd son erreur — la sécurité passe avant.
