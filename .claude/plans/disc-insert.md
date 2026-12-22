# disc-insert — disques PS1 et UMD PSP insérés à taille entière

Base console-build e5c187e1. Patch d'origine : wt/insertion-disques (non commité, base 44974a32).

- [x] Worktree + patch appliqué (3-way propre)
- [x] Test : seules PS1/PSP changent de taille insérée (autres consoles figées)
- [x] cargo test -p slot-ui complet, slot --lib/psp_handoff/quick_menu, clippy ±nds
- [ ] Rendus CPU avant/après (art-work/insertion-disques)
- [ ] Recette console (après accord)
- [ ] Review reviewer Opus + security Sonnet + design Opus
- [ ] PR vers console-build (sans ligne Design)

## Décisions
- 2026-12-22 psp_handoff : rouge sur la base sous Windows (comparaison de chaîne), vert avec la comparaison par Path.
