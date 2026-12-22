# disc-insert — disques PS1 et UMD PSP insérés à taille entière

Base console-build e5c187e1. Patch d'origine : wt/insertion-disques (non commité, base 44974a32).

- [x] Worktree + patch appliqué (3-way propre)
- [x] Test : seules PS1/PSP changent de taille insérée (autres consoles figées)
- [x] cargo test -p slot-ui complet, slot --lib/psp_handoff/quick_menu, clippy ±nds
- [x] Rendus CPU avant/après (art-work/insertion-disques)
- [x] Recette console : UMD clair/pixel, PS1 sombre/normal, retour PPSSPP ; console remise (md5 943c1019). Non fait : jeu sans étiquette.
- [x] Review reviewer Opus + security Sonnet + design Opus
- [x] PR vers console-build (sans ligne Design)

## Décisions
- 2026-12-22 psp_handoff : rouge sur la base sous Windows (comparaison de chaîne), vert avec la comparaison par Path.
- 2026-12-22 review r1 : reviewer PASS (1 mineur [PR] corrigé : PS1/PSP figés à 212 et 224 dans le test), sécurité PASS, design PASS.
