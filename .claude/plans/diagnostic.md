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
- [ ] `crates/slot/src/diagnostic_mask.rs` : masquage, testable seul (`tests/diagnostic_mask.rs`)
- [ ] `crates/slot/src/diagnostic.rs` : rapport pur à partir de faits (`tests/diagnostic.rs`)
- [ ] `crates/slot/src/server/diagnostic.rs` : collecte sur la carte + route `GET /api/diagnostic` (derrière la porte), `Reply::Text`
- [ ] `tests/server_diagnostic.rs` : 401 sans code, rapport avec code, secrets absents
- [ ] exemple `art-work/diagnostic/exemple.txt` relu ligne à ligne
- [ ] relectures reviewer + security-reviewer (« chercher ce qui fuit »)
- [ ] PR vers console-build, CI verte

## Hors périmètre
web/ (bouton), écran console, envoi automatique, rotation des journaux.

## Décisions
