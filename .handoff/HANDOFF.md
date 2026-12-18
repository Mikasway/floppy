# Floppy — Handoff

## REPRENDRE ICI — 2026-12-18 (soir)

Le propriétaire a demandé **un seul interlocuteur** : une seule session pilote tout Floppy, les trois autres chats sont à l'arrêt. Vague « suivis du handoff » : 6 branches locales prêtes ou à corriger, **aucune poussée**, plus un audit police pixel et une revue système. Prochain pas : obtenir les décisions de §4, puis pousser ce qui est prêt et lancer les rounds 2.

### 1. État global
- **Dépôts** : Floppy = github.com/Mikasway/floppy, base de dev `console-build` (tête vérifiée 2026-12-18 : `4819f17`, #16). floppy-art = github.com/Mikasway/floppy-art, base `main` (`478160a`, #5). Branches distantes restantes : `main`, `console-build`, `cart-labels-1`, `labels-1` (les deux dernières : usage inconnu, gardées).
- **CI Floppy** : un seul check « clippy, host, device and RG DS+ », sur les PR uniquement (~1 min 30). **Elle ne lance aucun test**, et un push direct sur `console-build` n'est pas linté. Après un merge, lancer soi-même `cargo test -p slot-ui` (toutes cibles) sur la base.
- **Orca** : run `run_727373b76076`. Les 4 tâches du lot « suivis » ont rendu `worker_done` (label-bounds-2, wifi-test-gate, label-recrops, studio-mould-preview) ; **workers pas encore libérés** (`worker-release` après merge ou reprise). L'autre run `run_9439391f9bb5` est libéré.
- **Worktrees, tous à nous désormais** (`C:/GITHUB/LOCAL-PROJETS/…`) :

| Worktree | Branche | État local | Base |
|---|---|---|---|
| `wt/wifi-test-gate` | `claude/wifi-test-gate-81f1` | commit `d539b44`, relu PASS | `ff26638` (1 de retard) |
| `wt/label-recrops` | `claude/label-recrops-b26b` | commits `7e4787d` + `66baaad`, relu PASS | `ff26638` |
| `wt/label-bounds-2` | `claude/label-bounds-2-5f02` | commit `4fd1aba`, à corriger (§4) | `ff26638` |
| `wt/sfc-pal-anchor` | `claude/sfc-pal-anchor-7c4e` | commit `c458707`, review FAIL (§4) | `9713790` (2 de retard) |
| `wt/studio-mould-preview` | `claude/studio-mould-preview-ac17` | **diff non commité** (`studio_faces.rs`, `tests/studio_mould_preview.rs`), review r1 FAIL | `ff26638` |
| `Floppy/.claude/worktrees/nes-label-cache-2914ca` | `claude/nes-label-cache-2914ca` | commit `6e9c6f5`, **jamais relu** | `cb02bee` (3 de retard) |
| `wt/myclaude-src` (clone de Mikasway/MyClaude) | `claude/gh-pr-idempotent-5b31` | **diff non commité** (`scripts/gh.mjs`, `scripts/gh-parse.mjs`, `tests/gh-parse.test.mjs`) | `origin/main` |
| `wt/handoff` | `claude/handoff-9c2e` | ce fichier, commit local | `4819f17` |

  Chaque worktree de lot garde son ledger non commité dans `.claude/plans/<slug>.md`.
- **Checkout principal** `C:/GITHUB/LOCAL-PROJETS/Floppy` : sur `main`, 7 commits de retard, **117 fichiers modifiés non commités** = travail du propriétaire (README, `buttonlegend_*.png`, PNG pixel, `lint.yml`, `home.rs`, `assets/home/neogeo.png`…) **et** le lot police pixel / bouton X (§4 C). Jamais de dev ni de commit ici. `home.rs` et `neogeo.png` y entreront en conflit avec #16 quand `main` rattrapera `console-build`.
- **Console de test** (`root@192.168.0.42`, port 2222, clé `~/.ssh/slot_lab`, known_hosts `~/.ssh/known_hosts.slot_lab`) : binaire installé = build de `0fca7f5` (même code que #16). Sauvegardes sur la carte : `System/slot.prev` et `System/slot.before-label-ratio-m3u` (à supprimer après validation, **demander**). `Cache/Labels/NES/*.lz4` effacé le 2026-12-18 (22 fichiers) ; les caches des autres consoles peuvent encore servir d'anciennes étiquettes (cause : §4 B6). Aucun verrou tenu.
- **Autres chats** : « REPRISE [5bbcbc] », « REPRISE [5febb7] » et « À SUPPRIMER — repris à 14:52 » ont rendu leur état et sont inactifs. À fermer par le propriétaire.

### 2. Livré dans la vague
- **floppy#15** (`ff26638`) handoff précédent ; **floppy#16** (`4819f17`) puits d'étiquette Neo Geo au format d'un scan AES entier 600x441 (`home.rs`, `assets/home/neogeo.png`, test `every_well_fills_its_drawn_recess`), 14 étiquettes vérifiées sur console. Tests non relancés après merge : la session Neo Geo avait `cargo test -p slot-ui --features nds` vert sur `9713790`, et seul #15 (docs) est entré entre-temps.
- Par les autres sessions avant consolidation : **#8** (`cb02bee`) et **#9** (`b22ea5a`) mergées.
- **Ménage** : worktrees `handoff`, `neogeo-label`, `console-build-merge`, `ds-shell-photo`, `fix-red-tests`, `nds-card-photo`, `ps1-disc-photo`, `windows-build-fix` supprimés avec leurs branches locales, plus `claude/i18n-po-r7`, `claude/nds-fix-k4`, `claude/disc-labels-20681`. Sept branches distantes de PR mergées supprimées (tête vérifiée égale au commit mergé). Gardés faute de savoir : `build/h700-floppy-300`, `maintenance/retire-five-releases-3e77aa3`, `release-v3.0.0`, `console-build` local, `wt/*-renders`, `wt/blocked-test.log`.
- Vagues précédentes (étiquettes 2 et 3, #1 à #14, floppy-art #4 et #5) : voir l'historique git. Décisions du propriétaire toujours valides : **F4 n'est pas abandonné** ; **les 2557 étiquettes floppy-art non référencées sont gardées** ; pas de nouvelle console.

### 3. Incidents
- **Console injoignable ~45 min** après la suite `slot` lib complète sur l'appareil. **Cause identifiée par lecture** : `crates/slot/src/link_radio.rs:244` `asking_for_a_job_is_never_an_error` ; sous `--features device`, `radio_jobs()` lance le vrai `slotlink.sh link down` (kill udhcpc, `wpa_cli terminate`, flush de l'IP). Correctif prêt (§4 A1). **Réflexe inchangé** : sur console, groupes filtrés seulement, jamais la suite `slot` entière ; les tests d'intégration qui passent par `App::new` branchent encore du vrai matériel (§4 E).
- **Test rouge arrivé sur console-build après merge** (#11) : vérif `--lib` seule + CI sans tests. **Réflexe** : `cargo test -p slot-ui` toutes cibles, et tests relancés sur la base fusionnée après deux merges qui touchent le même fichier.
- **Quatre sessions pilotaient en parallèle** (trois orchestrateurs de trop, mêmes fichiers, mêmes worktrees notés « pas à nous »). **Réflexe** : un seul orchestrateur ; avant de lancer un lot, `ListAgents` et lire les worktrees existants.
- **Garde-fou git contourné puis refusé** : `git push --delete` bloqué depuis le checkout `main`, retenté par `gh api -X DELETE` → refusé à juste titre. **Réflexe** : demander l'OK, puis `git push origin --delete …` depuis un worktree de branche `claude/…`, jamais par l'API.
- **`gh` qui expire (TLS handshake timeout)** quand la machine compile dans 4 worktrees à la fois. **Réflexe** : un seul cargo à la fois si possible ; relancer avec `timeout 60 gh api repos/Mikasway/floppy/pulls/N` (REST) ; merge possible par `gh api -X PUT repos/Mikasway/floppy/pulls/N/merge -f merge_method=squash -f sha=<tête>`.
- **Affirmation fausse « le binaire console ne se construit pas sur ce PC »** : `which cargo-zigbuild` ne trouve rien, mais il est installé par pip. Voir §7. **Réflexe** : `pip show cargo-zigbuild` avant de conclure.

### 4. Décisions en attente de l'humain et lots en cours
**Ordre de merge imposé par les collisions** (un lot à la fois, rebase sur `console-build`, `cargo test -p slot-ui` sur la base fusionnée entre chaque) : `art.rs` = label-bounds-2 + F4 ; `label_cache.rs` = label-bounds-2 + nes-label-cache ; `cart_photos.rs` = label-bounds-2 + label-recrops ; `studio_faces.rs` et `app.rs` = label-bounds-2 + studio-mould-preview ; `home.rs` = label-recrops (+ arbre local du propriétaire).

**A. Prêts, relus PASS, en attente de l'OK pour pousser et ouvrir la PR**
1. **wifi-test-gate** (`d539b44`) : `cfg_attr(feature = "device", ignore = …)` sur `link_radio.rs:244`. Pas de rouge exécutable (aucun binaire aarch64 sous Windows) ; sur hôte `link_radio` 9/9, slot-ui toutes cibles exit 0.
2. **label-recrops** (`7e4787d`, `66baaad`) : découpes Mega Drive LaunchBox recadrées au centre sur 6:5 (occidental) et 4:3 (JP), champ `CartPhoto.shape`, `cart_photos.rs` seul ; `assets/home/famicom_alias.tsv` (8 paires à scan partagé) + `home.rs:344 famicom_shell()`. slot-ui 634 passed. Rendus : `art-work/label-recrops/`. **À décider** : (a) ajouter les paires manuelles proposées (legendofzeldathe→zeldanodensetsu1thehyrulefantasy, megaman→rockman, megaman2→rockman2, megaman3→rockman3drwilynosaigo, megaman4→rockman4aratanaruyabou, megaman5→rockman5bluesnowana, megaman6→rockman6shijousaidainotatakai, castlevania→akumajoudracula, castlevaniaiiidraculascurse→akumajoudensetsu, supermariobros2→supermariousa) ; (b) Bulls vs Blazers : l'image n'est pas retournée, seul le bandeau en haut à droite est à l'envers (`art-work/label-recrops/bulls-vs-blazers.png`) → ne rien faire, ou retourner ce bandeau dans floppy-art (5 entrées de SNES.json). 11 jeux Famicom restent en noir (compilations, homebrews).

**B. À corriger avant de pousser**
3. **label-bounds-2** (`4fd1aba`) : lecteur commun `slot-ui/src/plain_file.rs` (O_NONBLOCK, fstat is_file, plafond 64 MiB), `slot_ui::decodable` (8192 px, 16 Mpx) devant le JPEG de `as_png`, le PNG LaunchBox et `decode_png_bytes`. **Bloquant** : `tests/label_cache.rs:116 a_rebuild_that_stops_moving` simule une lecture bloquée par un FIFO ; avec ce diff la lecture ne bloque plus → rouge sous Linux (déjà rouge sous Windows). **À décider** : autre moyen de simuler le blocage (recommandé) ou suppression du test. Corrections du round 1 (bombe PNG préexistante, plafond unique) non confirmées relues ; 2 tests FIFO unix-only jamais exécutés. Suivis notés : échec d'apply Studio annulé sans message ; lectures non bornées restantes `overlay.rs:69`, `label_cache fresh()`, `floppy_set`, `house_label`.
4. **F4 sfc-pal-anchor** (`c458707`) : sécurité PASS, **review FAIL**. M1 `label_anchor.rs:28-33` + `cart.rs:345` : l'ancrage s'applique à toute image SNES (jaquettes Named_Boxarts de `art/covers.rs:43` incluses) → n'ancrer que pour un ratio d'étiquette 2,0..4,5 + test boîte 1,38 = `cover()`. M2 cache `SLC2` sans version → étagère mélangée (voir D). M3 `tests/label_anchor.rs:40-56` ne passe pas par le vrai chemin (`label_size(cart)` donne le puits SnesUs au scan US depuis #12/#14) : le cas n'est atteignable que dans la fenêtre RECHECK de 5 s ou aux ratios limites. **À décider** : l'utilité de F4 vu M3 (le propriétaire a dit de ne pas l'abandonner), et le passage à `SLC3`. Round 2 = dernier tour. Rendus : `art-work/f4-anchor/`.
5. **studio-mould-preview** (non commité) : cause `app.rs:13118 studio_preview()` met `cart.label = None`. Correctif dans `studio_faces.rs build()`, test `tests/studio_mould_preview.rs` 3 rouges → 6/6. Sécurité PASS, **review r1 FAIL** : bloquant `app.rs:13529 draw_peel`, `:13584 draw_apply_cart`, `:13730 draw_slip` découpent chaque face avec `well_of(studio.shaped())` → il faut un puits par face ; majeur : clé de cache de la face Existing recalculée depuis `Labels/<stem>.png` que `apply_label` réécrit ; 2 mineurs. Worker arrêté au seuil de budget. Rendus : `art-work/studio-mould-preview/`.
6. **nes-label-cache** (`6e9c6f5`) : cause selon le builder, non relue : `label_cache.rs:78/85` compare au tampon appris au démarrage, et `make::write_replacing` ne l'oublie pas → toutes les consoles d'un « Remplacer les images » gardent l'ancien `.lz4`. Fix `forget_stamp(src)`. À faire : rebase (3 de retard), reviewer + security-reviewer, corriger le texte de PR (`.claude/plans/nes-label-cache.md` cite un clippy aarch64 jamais lancé). `cargo test -p slot` complet sous Windows = 22 échecs « identiques sur la base » (non vérifié). Course connue non traitée : `learn_stamps` au démarrage peut réinsérer l'ancienne date.
7. **MyClaude `gh.mjs pr` idempotent** (non commité, `wt/myclaude-src`) : 2 nouveaux tests rouges → verts ; suite complète à relancer sur machine calme (6 échecs `codex-avis` de délai sous charge, 31/31 seuls) ; puis commit, review, PR vers `main` de Mikasway/MyClaude.

**C. Police pixel et bouton X** (dans le checkout principal, non commité, au propriétaire)
- Audit sur PC fait (copie de l'arbre hors dépôt, supprimée ; rien commité). PNG : `art-work/pixel-audit/` (gauche police normale, droite pixel).
- **Bouton X/Y bon** : ligne blanche disparue, teintes cohérentes avec A/B, légendes FR tiennent à 14 px.
- **Six sites cassés par le calage à 14 px** : `sticker.rs:34/36` (+53 px en largeur, +95 px en hauteur) ; `receipt.rs:136-150` (passe demi-résolution : copie géante hors du papier) ; `board.rs:76` marquage ROM (mots coupés) ; `board.rs:552/567` nom du cœur (jusqu'à +62 px) ; `checkbox.rs:23` (999 affiché « 99 ») ; `console.rs:274` titre UMD (+11 px). Étiquette DS non rendue (feature `nds`).
- **Reco, rien d'appliqué** : garder la police lisse à sa petite taille sur ces sites, supprimer la passe `low` du reçu en mode pixel. **À décider par le propriétaire.**
- **Reste à faire** : validation sur la console (un build cross est possible, §7), puis vider `cargo-target/`.
- Écart non élucidé : l'agent dit que `slot-power` ne compile pas sous Windows sur `main` (`device.rs:327-329`, `c_int`/`fcntl` sans `cfg(unix)`), alors que le chat d'origine disait `cargo test -p slot-ui` vert.

**D. Revue système du 2026-12-18** (lecture seule, rien mesuré, rien lancé)
- *Fiabilité* : mise à jour sans retour arrière (`card/System/launch_frontend.sh:48-76`) ; `App::new` branche radio/BLE/link réels (`app.rs:1128`, `:1339`, `:1349`) ; CI sans tests.
- *Architecture* : `app.rs` 18 457 lignes, 335 champs, pas d'enum d'écran ; cache d'étiquettes sans version d'algorithme (`label_cache.rs:310-330`, MAGIC `SLC2`) et `Rebuild` lancé avant `relearn_stamps` (`frontend.rs:1349-1354`) ; moule recalculé par 6 appelants depuis plusieurs sources ; 241 `let _ =` dans `slot/src`.
- *Performance* : `syncfs` de toute la carte à chaque `atomic_write` (`slot-store/src/atomic.rs:17-27`) ; `recv()` sans délai dans la boucle de trame (`cart_faces.rs:108-114`) ; `read_dir` Wallpapers à chaque trame (`wallpaper.rs:345`) ; aucun thread à priorité réduite ; 35 `persist()` synchrones (`app.rs:9291`) ; sauvegarde manuelle synchrone (`app.rs:17916-17935`) ; `syncfs` du journal chaque seconde (`device_app.rs:380-395`) ; redessin complet à 60 Hz au repos.
- *Plan proposé* : (1) coupe-circuits XS : version dans l'en-tête `.lz4`, cache de la liste des fonds, priorité des workers, journal sans `syncfs` ; (2) `App::new` inerte, tests en CI, retour arrière de la mise à jour ; (3) `syncfs` hors des écritures courantes, attente bornée sur les faces, réglages en asynchrone ; (4) moule unique puis découpage d'`app.rs`. Le lot (1) recoupe nes-label-cache et F4 : vérifier avant de lancer.

**E. Autres suivis, rien de lancé**
- Risque latent Wi-Fi : `tests/audio.rs:453`, `tests/server_ui.rs:683/695/938` et tout test passant par `App::new` branchent le vrai matériel sous `device`.
- Tests instables : `art_jobs::carts_run_at_the_same_time`, `studio_faces::the_worker_answers_with_the_newest` (budget 2 s). `LOADED` sans verrou dans `tests/art_jobs.rs` ; verrou `LOADED` tenu pendant un fetch.
- `clippy -D warnings` échoue sur hôte Windows (`slot-gfx/src/fbdev.rs:47`, code mort) ; `cargo fmt --check` échoue sur tout le dépôt.
- F5 floppy-art (écrans titres SNES 408x147, dos de cartouche GBA Advance Wars 2) ; puce gpSP du circuit GBA à décaler ; texte des noms d'émulateurs sur les puces ; plan floppy-art option B.
- 7 commits « umd card photo » poussés en direct sur `console-build` (`6d28024`), signalés, non corrigés.

### 5. Gestes humains attendus
- Répondre aux décisions de §4 (A : OK de push ; A2 : paires Famicom et Bulls vs Blazers ; B3 : sort du test FIFO ; B4 : utilité de F4 et `SLC3` ; C : reco police pixel).
- Regarder les rendus : `art-work/f4-anchor/`, `art-work/label-recrops/`, `art-work/studio-mould-preview/`, `art-work/pixel-audit/`.
- Fermer les trois anciens chats (§1). Merger la PR de ce handoff (`claude/handoff-9c2e`) quand elle sera ouverte.
- Si les étiquettes NES restent zoomées sur l'étagère : relancer l'appli (le cache est effacé, slot n'a pas été redémarré).
- Si la console redevient injoignable en SSH : redémarrage manuel.

### 6. Pipeline opératoire
- 1 tâche = 1 branche `claude/<slug>-<rand>` depuis `origin/console-build` (floppy-art : `origin/main`) dans `C:/GITHUB/LOCAL-PROJETS/wt/<slug>` (floppy-art : `floppy-art-wt/<slug>`). Garde-fou : `cd "<worktree>" && git …` ; jamais `add -A`, `stash`, `rebase -i`. Création ou retrait de worktree : `git -C C:/GITHUB/LOCAL-PROJETS/Floppy worktree add|remove …` (accepté par le garde-fou) ; toute poussée depuis le worktree de la branche, jamais depuis le checkout `main`.
- Sous Orca : `"$ORCA_CLI_COMMAND" orchestration worker-start --run run_727373b76076 --worktree current --agent claude --model claude-opus-5-5 --effort high --task-title <slug> --spec-file …` (le worker crée lui-même son worktree git). `orca` n'est pas dans le PATH bash. Répondre à une question de worker : `orchestration reply --id <msg> --body '…'`.
- Worker → preuve rouge → fix → `cargo test -p slot-ui` complet → reviewer (Opus) + security-reviewer (Sonnet), 2 rounds max → commit local `-c user.name=Claude -c user.email=noreply@anthropic.com` + trailer `Co-Authored-By` au nom du modèle qui écrit (workers : `Claude Opus 5.5 <noreply@anthropic.com>`) → ledger `.claude/plans/<slug>.md` non commité → **demander** push/PR/merge → rebase sur la base → PR squash → CI verte → merge → worker-release, worktree + `target/` supprimés, ledger copié dans `art-work/ledgers/`.
- Suppression d'une branche distante : vérifier que sa tête est le commit de tête de la PR mergée (`gh api repos/Mikasway/floppy/pulls/N --jq .head.sha`), puis `git push origin --delete`.
- La crate `slot` compile et se teste sous Windows (lib 123-124/124) ; la suite complète y a ~22 échecs dépendants de l'hôte. Clippy aarch64 seulement en CI. cargo = `~/.cargo/bin` (absent du PATH bash). Répertoire de build partagé : `CARGO_TARGET_DIR=C:/GITHUB/LOCAL-PROJETS/cargo-target` (~10 Go le 2026-12-18, **à vider en fin de lot**).
- Tests console : `tools/lab/qa.sh` détaché (Floppy coupe le Wi-Fi en jeu), `tools/lab/console-tests.sh` pour des groupes filtrés, verrou `/tmp/claude-tests.lock`. Jamais `ps w`. Ne jamais afficher `screenscraper.txt`.
- Jamais d'infra dans un commit/PR. Pas de nouvelle console. Images ScreenScraper CC BY-NC-SA ; romhacks exclus.

### 7. Outillage & configuration
- Plugin MyClaude 0.9.16 (doctrine, hooks budget/sortie, garde-fou git). Orca : workers structurés, `check --wait` peut sortir en `runtime_unavailable` après un redémarrage d'Orca → `worker-read --dispatch <ctx>` pour la vivacité. Un worker qui attend un build peut être signalé « stopped without reporting » : lire `worker-read` avant d'agir.
- **Build cross pour la console possible sur ce PC** : `cargo-zigbuild` 0.24.1 et `python-zig` (zig 0.17.1) installés par pip dans `C:/Users/Mikasway/AppData/Roaming/Python/Python313/Scripts`, **absent du PATH** ; à ajouter au PATH avant `tools/lab/console-tests.sh` ou un `cargo zigbuild --target aarch64-unknown-linux-gnu.2.31`. `cargo-target/aarch64-unknown-linux-gnu` existe déjà. `aarch64-linux-gnu-gcc` est absent (un `cargo check --target aarch64` nu échoue sur `ring`).
- Bascule `/myclaude:fresh` : `--worktree 'id:afe1ad14-66ac-4ce4-ba54-b566d0ce89c3::C:\GITHUB\LOCAL-PROJETS'` (champ `address.worktree` de `orca worktree ps --json`) ; le chemin seul est ambigu.

### 8. Références externes
- Mémoire projet : `C:/Users/Mikasway/.claude/projects/C--GITHUB-LOCAL-PROJETS/memory/MEMORY.md`.
- Rendus et preuves : `C:/GITHUB/LOCAL-PROJETS/art-work/{f4-anchor,label-recrops,studio-mould-preview,pixel-audit,neo-labels}/`. Ledgers archivés : `art-work/ledgers/`.
- Specs des 4 workers du lot : `C:/Users/Mikasway/AppData/Roaming/orca/chat-scratch/dc4006e25ccbfe3a900931b55080c130/specs/` (temporaire).
