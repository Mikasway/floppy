# PPSSPP suit la langue de Floppy

Base : console-build 3dc5f0f3. Branche : claude/psp-langue-dbcc. Cadrage : brief du pilote (task_79dd5298668f).

## Faits
- Langue de Floppy : `Config/slot.state`, clé `language` (`fr`/`en`), français si absente (`crates/slot-store/src/slot_state.rs`).
- ppsspp.ini livré par la base de release (`System/PPSSPP/PSP/SYSTEM`), `Language = fr_FR`, copié une fois dans `Saves/PSP/SYSTEM`, puis au joueur.
- Le panneau PSP Floppy prend ses textes dans PPSSPP (`T(…)`, `fr_FR.ini`, anglais par défaut) : il suit la même clé.
- Aucun `.po` côté PPSSPP ni côté carte : le circuit `locales/fr.po` n'est pas touché, aucune chaîne d'interface nouvelle.

## Tâches
- [x] Test dans `card/test-psp.sh`, rouge avant le correctif
- [x] `card/System/external/psp-language.sh`, appelé par `psp.sh` avant chaque lancement
- [x] `card/LISEZMOI.txt`
- [x] Suites : test-psp, coresave, led, lid verts ; slotlink rouge sous charge, vert seul ; slot-ui 727/0 dont i18n_po. repair rouge deux fois sur ce PC (« a hung unmount did not reboot »), launch interrompu après 20 min sans conclure ; scripts et tests des deux identiques à la base, qui n’a pas été rejouée
- [x] Review r1 : sécurité PASS ; reviewer 2 mineurs (copie des réglages livrés non atomique, garde sans test) corrigés, pas de round 2 dû
- [x] PR #71 vers console-build, CI verte (pas de merge)

## Décisions
- 2026-12-23 `language` absente → fr_FR (ce que Floppy affiche alors) ; valeur inconnue → en_US (brief). Coût si faux : menu PPSSPP dans l'autre langue, rien de perdu.
- 2026-12-23 langue changée dans PPSSPP → reprise de Floppy au lancement suivant (un seul réglage, demandé).
- 2026-12-23 ppsspp.ini absent : créé seulement si la carte n'en livre pas, sinon une copie ratée empêcherait à jamais la copie des réglages livrés.
