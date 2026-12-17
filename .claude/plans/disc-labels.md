# Ledger — disc-labels (lot B)

Branche claude/disc-labels-20681, base origin/console-build 35f7def. Push/PR/review : orchestrateur.

## Cases
- [x] 1. Ledger
- [x] 2. floppy_set::system : NDS/PS1/PSP + test du périmètre
- [x] 3. disc_key.rs : clé PS1/PSP = stem exact, jamais de CRC
- [x] 4. Priorité floppy_set avant covers.rs (PS1/PSP), NDS chemin existant
- [x] 5. Images floppy-art NDS/PS1/PSP passées telles quelles (pas de Label::full)
- [~] 6. cargo test --workspace : rouge préexistant sur hôte Windows (slot-power device.rs c_int/fcntl hors cfg(unix), slot unix-only). Vérif faite : clippy slot --lib --profile test aarch64 (device / device,nds,romm) exit 0 ; tests floppy_set+disc_key+rom 7/7 via harnais Windows (make/update stubés), avec et sans nds
- [~] 7. Review round 1 : PASS (reviewer + sécurité), 6 mineurs corrigés :
  - 4e8611a : disc_key ne garde que is_disc ; keys() = cart.stem (scan.rs le calcule déjà).
  - f7eb724 : real() via is_disc (+ Nds sous cfg) ; passthrough borné : fichier ≤ 2 Mo, webp dont
    l'en-tête dit un côté > 2048 refusé AVANT décodage (image_webp lu dans floppy_set, make.rs
    intact), PNG dont l'IHDR dit un côté > 2048 refusé ; doc du module ≤ 100 col.
  - 79e57ea : tests webp RGBA inline (alpha conservé), Ps1/Psp/Nds(cfg), bornes.
  - commit suivant : rustfmt de png_fits, ledger.
  - Vérif : harnais Windows 8/8 avec et sans nds, clippy --tests -D warnings du harnais exit 0
    (2 variantes) ; rustfmt : seuls restent 2 écarts préexistants sur 35f7def (l.41, l.313).
  - Clippy aarch64 device et device,nds,romm : exit 0, via les wrappers cargo-zigbuild
    (CC/CXX/AR/LINKER) avec CARGO_ZIGBUILD_ZIG_COMMAND exporté (sinon ar ne trouve pas zig).
  - Review round 2 : bloquant [PR] — un JPEG était décodé en entier avant toute borne (bombe
    mémoire). Décision utilisateur 2026-12-17 : n'accepter que PNG et webp pour NDS/PS1/PSP
    (header_fits) + test JPEG 4096 (échoue sans le correctif). Harnais 8/8 avec et sans nds,
    clippy hôte et aarch64 exit 0, relecture sécurité ciblée PASS.
  - Incident : le worktree d'origine sous Floppy/target a été supprimé par un nettoyage externe ;
    travail poursuivi dans un worktree détaché hors de target/.
- [x] 8. Commits locaux

## Brief

# Lot B — Floppy : étiquettes NDS / PS1 / PSP depuis floppy-art (langue : français)

Dépôt : Floppy (github.com/Mikasway/floppy, fork Rust de slot. pour Anbernic RG34XX SP). Tu es dans ton worktree, base `origin/console-build` (35f7def) — après création : `git fetch && git reset --hard origin/console-build`. Applique `/myclaude:pipeline` pour CE lot jusqu'à la PR ouverte **vers console-build**. **Merge interdit.** Question → `orca orchestration ask`, jamais une supposition.

## Contrat (NON négociable, partagé avec le lot A floppy-art)
Lire : C:\Users\Mikasway\AppData\Local\Temp\claude\80d90bd97a21863d\383ac50c-2d1a-448f-98b6-d0698c7eb977\scratchpad\contract.md
Les index NDS/PS1/PSP.json n'existent pas encore en ligne (lot A en cours) : tests unitaires sur fixtures, pas de dépendance réseau.

## Faits relevés (console-build 35f7def, à re-vérifier)
- floppy_set.rs : keys() l.180-199 = CRC32 via rom::cached_crc (NeoGeo = stem + parent ; NES/SNES + bare_crc) ; system() l.83-95 = 9 plateformes, Ps1/Psp/Nds → None ; test only_cartridge_systems_have_a_set l.272-277 asserte Ps1/Psp None. Index GET {FLOPPY_ART}{system}.json, cache Cache/art/floppy, FRESH 6 h ; picture() l.236-247, safe_path l.75-80.
- rom.rs rom_crc l.7-18 : fichier entier, pas de plafond.
- Labels aujourd'hui : PS1/PSP = covers.rs libretro thumbnails par nom (best_match) ; NDS = voie handheld jobs.rs label_for (floppy_set puis ART_BASE art.slot-cfw.fyi par CRC).
- Label::full recadre selon la plateforme (support entier → étiquette) ; tailles house_label.rs : PSP 1280×661, PS1 1024×1024, NDS 1024×1104.

## Tâches
1. Ledger `.claude/plans/disc-labels.md` (ce brief + contrat, cases), commité.
2. floppy_set.rs `system()` : Nds→"NDS", Ps1→"PS1", Psp→"PSP". Remplacer le test only_cartridge_systems_have_a_set par un test qui reflète le nouveau périmètre (aucun système restant sans set ne doit en gagner un par accident).
3. Clé : NDS = CRC (chemin existant). PS1/PSP = stem exact du fichier (m3u ou image disque), JAMAIS de CRC pour ces deux (ne pas hasher des chd de centaines de Mo) — logique dans un fichier neuf `disc_key.rs` à côté de floppy_set.rs (1 fichier = 1 fonctionnalité), avec ses tests (stem avec parenthèses/espaces/points multiples, m3u, chd).
4. Priorité : PS1/PSP interrogent floppy_set AVANT covers.rs ; covers.rs reste le repli quand la clé est absente. NDS : chemin existant (floppy_set puis ART_BASE) — vérifier qu'il prend bien le nouvel index.
5. Label::full : pour NDS/PS1/PSP issus de floppy-art, image passée telle quelle (déjà recadrée). Ne pas changer le recadrage des repli (covers.rs / ART_BASE) ni des 9 autres plateformes — si la source n'est pas connue à cet endroit, remonte la question au lieu de bricoler.
6. Vérif : `PATH="$HOME/.cargo/bin:$PATH" cargo +1.96-x86_64-pc-windows-gnu test --workspace` complet, exit 0 (passe la sortie par sortie.mjs si le hook l'exige). Note : 3 tests rouges préexistants possibles dans app.rs — si c'est le cas, prouve-le sur origin/console-build sans ta modif et liste-les, ne les corrige pas.
7. Review : `reviewer` (model opus) + `security-reviewer` (model sonnet) dans le même message, 2 rounds max.
8. Commits par chemin explicite (jamais add -A / -a / stash ; hook git-guardrails : `git -C <chemin LITTÉRAL>`), `git -c user.name=Claude -c user.email=noreply@anthropic.com commit`, trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Push de ta branche claude/… + PR vers console-build (corps terminé par `🤖 Generated with [Claude Code](https://claude.com/claude-code)`).

## Ne touche PAS
scan.rs, house_label.rs, covers.rs hors l'ordre de priorité, les 9 autres plateformes, app.rs, la console (aucun déploiement : le test console sera fait par l'orchestrateur après les deux lots), le checkout principal (fichiers modifiés par l'utilisateur), main, console-build.

## Fin
worker_done avec : branche, URL PR, fichiers:lignes touchés, résultat cargo test (compte), verdicts review.

## Contrat

# Contrat commun floppy-art ↔ Floppy (NDS / PS1 / PSP) — validé par l'utilisateur 2026-12-16 (a1 b1 c1 d1)

- Fichiers d'index à la racine de floppy-art : `NDS.json`, `PS1.json`, `PSP.json`. Format IDENTIQUE aux index existants (ex. GBA.json) :
  `{"<clé>": {"region": "<us|eu|jp|wor|…>", "support-texture": "files/<2 premiers hex>/<sha1 du fichier>.webp"}}` — `wheel` absent (pas de logo pour ces systèmes). JSON compact, clés triées, comme convert.py le produit.
- Clé NDS : CRC32 du fichier ROM, 8 hex MAJUSCULES (même format que GBA.json), calculé comme Floppy rom::cached_crc (fichier entier ; zip = entrée ROM).
- Clé PS1 / PSP : le NOM DE FICHIER SANS EXTENSION, exactement tel quel (casse, espaces, parenthèses conservés), de l'entrée vue par Floppy (un .m3u → stem du m3u ; un .chd/.iso/.cso/.pbp isolé → son stem). Aucune normalisation. C'est le même stem que /mnt/sdcard/Labels/<PLAT>/<stem>.png sur la console.
- Images : déjà recadrées (fenêtres fixes par plateforme, décisions utilisateur : PSP disque entier détouré centré, PS1 inchangé, NDS autocollant seul). webp qualité 90. Tailles cibles (slot-ui house_label.rs) : PSP 1280×661, PS1 1024×1024, NDS 1024×1104. Floppy NE RECADRE PAS ces images : Label::full doit les passer telles quelles pour NDS/PS1/PSP.
- Identifiant système (nom de fichier d'index, `{FLOPPY_ART}{system}.json`) : `NDS`, `PS1`, `PSP`.
- Couverture : les 229 jeux de l'utilisateur seulement (NDS 49, PS1 101, PSP 79). Romhacks exclus. Licence images ScreenScraper CC BY-NC-SA.
- Hors périmètre : lecteur chd/cso/serial, scan.rs (les .chd membres d'un m3u restent sans étiquette), house_label.rs, le reste de covers.rs.
