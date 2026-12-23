# un-seul-jeu (base 3dc5f0f3)
But : avec un seul jeu sur la carte, Floppy ouvre l'étagère comme d'habitude ; A lance le jeu, MENU maintenu / Éjecter y ramènent. Une PR vers console-build, merge par l'orchestrateur.
Décision du propriétaire (23/12). La reprise d'une partie laissée en cours ne change pas.
Hors lot : README, BaseOS et chargeur, CI, web/, psp.sh, essai sur console (pilote).

- [x] 1. Tests du défaut, rouges avant le correctif
- [x] 2. Retrait des quatre usages de `single_cart` (app.rs : allumage, menu en jeu, mode enfant, éjection) et de la fonction
- [x] 3. Étagère à une cartouche : centrage, Gauche/Droite, L1/R1, favori, sélection, étagère vide
- [x] 4. Suites complètes slot et slot-ui
- [x] 5. Planche normal + pixel, relecture design
- [x] 6. Relectures code et sécurité, PR (CI et essai console : voir la PR)

## Décisions
- Aucune chaîne d'interface ni phrase de card/LISEZMOI.txt ne parle du mode retiré : rien à changer dans floppy.pot, fr.po, i18n-fr.py ni LISEZMOI.
- 2026-12-23 Trouvé par le test : avec un seul jeu PSP et l'application PPSSPP, Floppy lui rendait le jeu à chaque retour, sans fin. Même cause, même correctif, test dans psp_handoff.rs.
- 2026-12-23 Mode enfant : MENU avec un seul jeu ne faisait rien ; il ramène maintenant à l'étagère, comme avec plusieurs jeux.
- Tests réécrits : single.rs (one_cart_boots_straight_into_the_game, one_cart_boots_even_when_slot_state_names_a_cart_that_is_gone, eject_is_refused_with_only_one_cart), kid_mode.rs (single_cart_menu_does_nothing_and_makes_no_sound), in_game_menu.rs (exit_game_is_not_offered_with_only_one_cart), recents.rs (a_one_game_card_is_still_a_one_game_card_with_recents_on).
- 2026-12-23 Première suite complète : 5 rouges, tous côté tests, qui comptaient sans le dire sur le lancement d'office ou sur l'éjection refusée. Corrigés : refusal.rs (the_alert_is_gone_before_the_cart_is), app.rs (the_reveal_waits_for_the_power_on_to_finish), before_load.rs (it_outlives_the_session, qui éprouve enfin une vraie éjection), swap.rs (nothing_but_the_renderer_takes_a_frame : 16 échecs sur 60 sous charge avant, 0 sur 80 après), et le nouveau test des épaules dans single.rs.
- 2026-12-23 core.rs (a_cart_the_real_core_refuses_comes_back_out_of_the_slot) corrigé aussi : ignoré ici faute de cœur mGBA, il aurait échoué ailleurs.
- 2026-12-23 Round 1 : sécurité PASS ; code FAIL sur les seuls tests ci-dessus ; design sans défaut, rendu du menu en jeu demandé et fait.
- 2026-12-23 Suites complètes slot et slot-ui : 271 binaires, 3396 réussis, 0 échec, 9 ignorés. Round 2 : code, sécurité et design PASS.
