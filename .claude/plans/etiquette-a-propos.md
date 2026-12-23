# Étiquette À propos : la vraie machine, des textes Floppy

Base : origin/console-build 888ddb29. Branche : claude/etiquette-a-propos-546b. PR vers console-build, le pilote fusionne.
Source : brief validé par le propriétaire le 23/12 (`cargo-target/brief-etiquette-a-propos.md`, hors dépôt).

- [x] Captures avant
- [x] Tests rouges : `slot-ui/tests/sticker.rs`, `slot/tests/network_ui.rs`
- [x] Nom détecté (« ANBERNIC RG34XX SP »), « FLOPPY » pour une machine inconnue
- [x] Batterie, écran, versions : ligne omise si la valeur ne se lit pas
- [x] Lignes Floppy à la place de AGS-102, 5V 1.5A, S/LOT-USA, ITHACA
- [x] Crédits réécrits, tous gardés
- [x] Nom par défaut des Connexions : « RG34XX SP »
- [x] Captures après, mesures, planches
- [x] Suites slot-ui et slot, clippy
- [x] PR, relectures code, sécurité et design (2 tours au plus)

## Décisions
- 2026-12-23, pilote : le numéro sous le code-barres reste l'empreinte de la version, sans libellé. Écart au brief, qui listait le numéro de série : celui de la puce identifierait la console sur une capture, et sa lecture sous BaseOS n'est pas prouvée. Réversible.
- 2026-12-23, pilote : MODEL NO. FLP-34SP seulement sur la RG34XX SP, ligne omise ailleurs.
- 2026-12-23 : l'étiquette de la RG DS+ ne change pas ; elle garde ses textes.
- 2026-12-23 : « INSERT CART TO PLAY » est en bas à gauche, pas sous le panneau : le nom RG34XX SP y perdait environ 8 % de sa taille.
- 2026-12-23 : 720x480 sans cible connue prend « RG34XX SP » comme nom des Connexions ; les cibles rg34xx et rgsp gardent leur vrai nom.

## Clôture (2026-12-23)
- Suites sur 7c76f9d8 : slot-ui 751 réussis, 0 échec ; slot 2720 réussis, 1 échec intermittent connu (`romm_api pairing_requests_send_no_authorization`, vert rejoué seul). b4aa0347 ne change que `slot-ui/tests/sticker.rs`, rejoué : 20 réussis. Clippy de l'espace de travail propre.
- 1er tour : sécurité PASS ; design PASS ; code, deux mineurs dans les tests, corrigés et prouvés par sabotage. Pas de 2e tour (aucun bloquant, majeur ni point de sécurité).
- Préexistant, hors lot : les consoles 640x480 autres que la 35XX SP et la 35XX H s'appellent « RG35XXSP » par défaut ; BASEOS_VERSION et BASEOS_MODEL n'ont pas de longueur maximale ; la police pixel (Jersey 10) n'est créditée que dans le README et LISEZMOI ; petit texte et 0 barré (lot 7).
