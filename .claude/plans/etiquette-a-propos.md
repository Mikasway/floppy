# Étiquette À propos : la vraie machine, des textes Floppy

Base : origin/console-build 888ddb29. Branche : claude/etiquette-a-propos-546b. PR vers console-build, le pilote fusionne.
Source : brief validé par le propriétaire le 23/12 (`cargo-target/brief-etiquette-a-propos.md`, hors dépôt).

- [ ] Captures avant
- [ ] Tests rouges : `slot-ui/tests/sticker.rs`, `slot/tests/network_ui.rs`
- [ ] Nom détecté (« ANBERNIC RG34XX SP »), « FLOPPY » pour une machine inconnue
- [ ] Batterie, écran, versions : ligne omise si la valeur ne se lit pas
- [ ] Lignes Floppy à la place de AGS-102, 5V 1.5A, S/LOT-USA, ITHACA
- [ ] Crédits réécrits, tous gardés
- [ ] Nom par défaut des Connexions : « RG34XX SP »
- [ ] Captures après, mesures, planches
- [ ] Suites slot-ui et slot, clippy
- [ ] PR, relectures code, sécurité et design (2 tours au plus)

## Décisions
- 2026-12-23, pilote : le numéro sous le code-barres reste l'empreinte de la version, sans libellé. Écart au brief, qui listait le numéro de série : celui de la puce identifierait la console sur une capture, et sa lecture sous BaseOS n'est pas prouvée. Réversible.
- 2026-12-23, pilote : MODEL NO. FLP-34SP seulement sur la RG34XX SP, ligne omise ailleurs.
- 2026-12-23 : l'étiquette de la RG DS+ ne change pas ; elle garde ses textes.
