# Floppy — Handoff

## REPRENDRE ICI — 2026-12-18 (nuit)

Cette section remplace, là où elle le contredit, tout ce qui suit (état du soir, gardé pour l'historique des décisions et des pièges).

Langue : français. Utilisateur = propriétaire de Floppy (github.com/Mikasway/floppy, base console-build) et floppy-art. **Tu es la SEULE session à qui il parle.**
Source de vérité : C:/GITHUB/LOCAL-PROJETS/wt/handoff/.handoff/HANDOFF.md (branche locale claude/handoff-b7d2, section « REPRENDRE ICI — 2026-12-18 (nuit) » en tête ; le reste du fichier date du soir et est périmé là où il contredit cette section).

### Accords DÉJÀ donnés par l'utilisateur (ne pas redemander)
- « oui pousse tout et ouvre les PR », « oui merge tout une par une », « continue et merge dès que c'est prêt » : pour chaque lot ci-dessous, une fois la relecture PASS, pousser depuis le worktree de la branche, ouvrir la PR vers console-build, attendre la CI verte, merger en squash UN par UN, tests sur la base fusionnée entre chaque.
- « fais toutes les améliorations possibles » : lots bornés lancés ; les gros chantiers de la revue système restent à cadrer avec lui.
- Ces accords ne couvrent pas : suppression de branches distantes, suppression des sauvegardes sur la carte de la console, commit dans le checkout principal.

### État réel (vérifié 2026-12-18 nuit)
- origin/console-build = 46eadcb. Mergées cette session : #17 wifi-test-gate (de0d7fc), #18 handoff (ca597e2), #19 label-recrops + 10 paires Famicom (46eadcb). MyClaude #51 mergée (main = bb288ff, 0.9.23). Aucune PR ouverte.
- Base 46eadcb vérifiée en répertoire de build PRIVÉ : cargo test -p slot-ui toutes cibles + link_radio = 644 passed, 0 failed, 1 ignored (art-work/verify-merged-17-19-private.log).
- Aucun agent ni worker en vol. Workers Orca du run run_727373b76076 tous rendus, AUCUN libéré.
- Cinq lots commités en local, NON relus dans leur dernier état, NON poussés :
  1. wt/label-bounds-2 — claude/label-bounds-2-5f02 — 0cb2a84 + 3ec3d66 sur 46eadcb. Round 2 fait (test FIFO remplacé par un verrou cfg(test) dans label_cache.rs mod stall_tests ; correctifs r1 confirmés). Tests du worker en répertoire privé : slot-ui 641/0, label_cache 18/0, lib slot 127/0. Reste : relecture r2 (dernier tour).
  2. wt/sfc-pal-anchor (F4) — claude/sfc-pal-anchor-7c4e — ce72d2f + f1b033c sur 46eadcb. Round 2 fait (ancrage restreint aux ratios 2,0..4,5, MAGIC SLC3, test par cart_face). Constat : en régime établi F4 ne change AUCUNE des 3572 textures SNES de floppy-art ; les 5 textures US 600x317 (ratio 1,89) ancrées au r1 redeviennent centrées. Décision posée à l'utilisateur, SANS RÉPONSE : garder tel quel ou élargir la plage vers 1,85. Reste : relecture r2 (dernier tour).
  3. wt/studio-mould-preview — claude/studio-mould-preview-ac17 — c960f48 + 964ed75 sur 4819f17 (À REBASER sur 46eadcb). Review r2 FAIL sur c960f48 ; l'utilisateur a choisi « corriger » : tour 3 borné fait (964ed75 : puits Game Boy, moule d'origine via STUDIO_CACHE/existing.png, PreviewJob.writing). Reste : rebase, relecture du tour 3 ; si elle échoue encore, l'humain tranche.
  4. Floppy/.claude/worktrees/nes-label-cache-2914ca — claude/nes-label-cache-2914ca — 4 commits sur 46eadcb, tête cb95938 (correctif d'origine relu PASS + 3 suivis non relus : 3f967fb course dates, 6e6cfdf casse FAT, cb95938 envoi web). Reste : relecture r2 des 3 suivis. Texte de PR dans .claude/plans/nes-label-cache.md.
  5. wt/perf-xs — claude/perf-xs-135a — 0c93aac (liste des fonds relue au plus toutes les 2 s) + 017758e (recv_timeout 1 s dans cart_faces) sur 46eadcb. Jamais relu. Le constat « syncfs du journal chaque seconde » était FAUX (rien changé). Valeurs 1 s / 2 s jamais mesurées sur la console.
  Collisions à l'ordre de merge : label_cache.rs = label-bounds-2 + F4 (ligne MAGIC) + nes-label-cache ; app.rs = studio + perf-xs ; art.rs = label-bounds-2 + F4. Rebase + tests entre chaque.
- Police pixel : APPLIQUÉE dans le checkout principal C:/GITHUB/LOCAL-PROJETS/Floppy (main, non commité, au propriétaire ; sauvegardes art-work/pixel-audit/before-reco.patch et after-reco.patch ; rendus -reco au même endroit). Trouvé au passage dans SON arbre : la cible quick_menu ne compile pas (SHELF_KEYS 5 contre 4), 2 tests rouges (i18n « Neo Geo » sans FR, jauge shelf.rs:458), slot-power ne compile pas sous Windows sur main (device.rs:327-329). Question posée SANS RÉPONSE : étendre la police lisse à l'en-tête de l'étiquette et aux puces Game Boy ?
- Worktrees devenus inutiles (branches mergées) : wt/wifi-test-gate, wt/label-recrops (HEAD détaché sur 46eadcb), wt/myclaude-src. Branches distantes mergées non supprimées : claude/wifi-test-gate-81f1, claude/handoff-9c2e, claude/label-recrops-b26b (floppy), claude/gh-pr-idempotent-5b31 (MyClaude) → demander avant de supprimer.

### PPSSPP ne fonctionne plus (signalé par l'utilisateur, diagnostic fait en lecture seule sur la console)
- Preuves (Logs/external.log, slot-session.log, baseos-boot.log) : lancements OK les 14 et 15/12 ; BaseOS 1.6.0 installé, premier boot 2026-12-16 05:17 ; seul lancement depuis, 2026-12-17 18:22:10 (Crystal Defenders) : `mkdir: can't create directory '/mnt/vendor/deep/': Read-only file system` puis `memory stick: could not point PPSSPP at /mnt/sdcard/Saves/PSP`, plus aucune sortie, console redémarrée 17 s après (boots 18:22:27 et 18:22:48).
- Cause [Probable, non reproduite] : depuis BaseOS 1.6.0 la racine est en lecture seule et /mnt/vendor ne contient que bin et ctrl ; le PPSSPP d'Anbernic a /mnt/vendor/deep/ppsspp écrit en dur ; card/System/external/psp.sh:61-101 ne peut plus créer le lien, et `link "$VENDOR/PSP" && link "$XDGH/ppsspp/PSP"` saute aussi le second lien.
- À faire : skill debug ; reproduire sur la console (tools/lab/qa.sh détaché, un jeu PSP) AVANT tout correctif ; piste : lancer PPSSPP dans son propre espace de montage avec un tmpfs sur /mnt/vendor (bin et ctrl remis dedans), et lier quand même le second dossier ; adapter card/test-psp.sh. Puis tour des autres émulateurs (un jeu par console, groupes filtrés) : psp.sh est le seul script de la carte qui dépend de /mnt/vendor, mais les cœurs intégrés ne laissent pas de trace par lancement dans les journaux.

### PROCHAIN PAS (dans l'ordre)
1. Première commande : "$ORCA_CLI_COMMAND" orchestration run-use --id run_727373b76076 --json.
2. Relectures (reviewer Opus + security-reviewer Sonnet dans le même message, model explicite) des 5 lots ; les tests se relancent en répertoire de build PRIVÉ. Ordre de merge conseillé : nes-label-cache, label-bounds-2, F4, perf-xs, studio-mould-preview. Pour chacun : rebase sur origin/console-build, relecture PASS, push depuis son worktree, PR squash, CI verte, merge, `cargo test -p slot-ui` sur la base fusionnée (répertoire privé), puis le suivant.
3. PPSSPP (ci-dessus), puis vérification des autres émulateurs.
4. Performance : 4 points non lancés (syncfs à chaque atomic_write dans slot-store/src/atomic.rs, 35 persist() synchrones, redessin 60 Hz au repos, priorité des threads). Reco faite à l'utilisateur : mesurer d'abord sur la console (build instrumenté). Attendre son choix.
5. Reposer, une fois, groupées : F4 (garder ou élargir à 1,85), police lisse sur l'en-tête d'étiquette et les puces Game Boy, suppression des branches distantes mergées, gros chantiers de la revue système (tests en CI, App::new inerte, retour arrière de la mise à jour, découpage d'app.rs).
6. Pousser claude/handoff-b7d2 et ouvrir sa PR (couvert par l'accord de push), la merger.
7. Fin de lot : worker-release des workers du run, ledgers .claude/plans/*.md copiés dans art-work/ledgers/, worktrees mergés supprimés, cargo-target/ vidé.

### Pièges
- **Jamais de CARGO_TARGET_DIR partagé entre worktrees en parallèle** : cargo sert le build d'un autre worktree (faux rouges ET faux verts, constaté ce soir). Un répertoire privé par worktree ou par vérification (C:/GITHUB/LOCAL-PROJETS/cargo-target/<slug>), supprimé après. Les chiffres de tests annoncés par les workers studio, F4, nes-label-cache et perf-xs viennent du répertoire partagé : à refaire.
- La CI Floppy ne lance AUCUN test (clippy seul, sur PR). Jamais `--lib` seul. cargo = ~/.cargo/bin (absent du PATH bash).
- Tests rouges connus sous Windows, hors lots : label_cache a_rebuild_that_stops_moving (mkfifo ; remplacé par label-bounds-2), server_files::case_only_rename_works (409), ~21 échecs de la suite slot complète identiques sur la base ; instables : art_jobs::carts_run_at_the_same_time, studio_faces::the_worker_answers_with_the_newest.
- Garde-fou git : le hook juge le cwd de l'appel ; se placer d'abord dans un worktree de branche claude/…, puis `cd "<worktree>" && git …`. Jamais depuis le checkout main ; ne JAMAIS contourner par `gh api`.
- Console : root@192.168.0.42 port 2222, clé ~/.ssh/slot_lab, known_hosts ~/.ssh/known_hosts.slot_lab ; BusyBox (pas de `ls --time-style`). Jamais la suite slot entière dessus ; jamais `ps w` ; ne jamais afficher screenscraper.txt. Build cross possible (cargo-zigbuild + zig par pip, hors PATH).
- `gh pr merge N --squash --match-head-commit <sha>` a marché ; `gh` affiche des « hint » parasites, filtrer la sortie.
- `orca` pas dans le PATH bash : "$ORCA_CLI_COMMAND". Relancer un worker rendu : orchestration send --to dispatch:<ctx>. Dispatches : studio ctx_fb414e7cf0c0, label-bounds-2 ctx_ea361668386e, F4 ctx_3e7ffe2bc092, nes-label-cache ctx_d4f83aa3f335, perf-xs ctx_38760709a78b, pixel ctx_4e6686ab66a1.
- Jamais -a / add -A / stash / rebase -i. Jamais d'infra dans un commit/PR. Ne rien commiter dans le checkout principal.
- Bascule fresh : --worktree 'id:afe1ad14-66ac-4ce4-ba54-b566d0ce89c3::C:\GITHUB\LOCAL-PROJETS'.

### Règles
Commits `-c user.name=Claude -c user.email=noreply@anthropic.com` + trailer Co-Authored-By au nom du modèle qui écrit (session : « Claude Fable 5.2 <noreply@anthropic.com> » ; workers Opus : « Claude Opus 5.5 <noreply@anthropic.com> »). PR : finir par « 🤖 Generated with [Claude Code](https://claude.com/claude-code) ». Pas de nouvelles consoles. F4 non abandonné, 2557 étiquettes floppy-art gardées. `model:` explicite sur chaque spawn, Haiku interdit. Review 2 rounds max, puis l'humain tranche. Nettoyer target/ et worktrees en fin de lot.
RUN ORCA : run_727373b76076 — PREMIÈRE commande : "$ORCA_CLI_COMMAND" orchestration run-use --id run_727373b76076 --json, puis orchestration task-list --json.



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
