# Lot tests-rouges — inventaire et plan

Base : `origin/console-build` d35752aa. Branche `claude/tests-rouges-5de2`.
But : `cargo test -p slot` et `cargo test -p slot-ui` complets à exit 0 sous Windows, tests de
temps réel stables sous charge, clippy vert en local, `card/test-psp.sh` vert en local.

## Contexte des mesures

- Windows 11, 12 cœurs logiques. Pendant toutes les mesures, d'autres lots compilaient :
  processeur entre 96 et 100 %, 12 à 18 `rustc` en parallèle.
- La CI ne lance aucun test (`lint.yml` = clippy seulement). Le dépôt lance ses tests par
  `cargo nextest` (un processus par test). `cargo test` lance les tests d'un binaire dans des
  fils du même processus : tout état global du processus devient partagé.
- Pas de Linux sur ce PC (pas de WSL) : rien n'a pu être rejoué sous Linux.

Catégories : (a) défaut du test ; (b) défaut du produit révélé sous Windows ; (c) propre à la
console Linux, gardé pour Linux par `cfg`.

## Inventaire

| Test | Cause prouvée | Cat. | Correctif |
|---|---|---|---|
| `bootlogo` (6 tests) | `bootlogo.rs:277` `File::open(dir)?.sync_all()` : Windows refuse d'ouvrir un dossier comme un fichier (os error 5). | c | Produit, 3 lignes : la synchronisation du dossier est gardée par `cfg(unix)`. Linux inchangé. |
| `romm_conf::client_id_stays_stable_once_written` | `romm/conf.rs:143` lit `/dev/urandom`, absent sous Windows (os error 3). | c | Test gardé par `cfg(unix)`, raison écrite. |
| `wifi_sp` (3 tests) | Le test attend `{root}/System/slotlink.sh` écrit à la main avec `/` ; le produit fait `root.join(..)`, donc `\` sous Windows. | a | Le test construit l'attendu avec `Path::join`. |
| `server_files::case_only_rename_works` | `server/files.rs:370` : `same_inode` est un bouchon `false` hors unix. Sur un disque insensible à la casse, `tetris.gb` → `Tetris.gb` voit « la destination existe » et rend 409. | b (petit) | Produit, hors unix seulement et pour les seuls déplacements de fichiers (`same_file`) : compare les chemins canoniques. Unix inchangé, renommage d'un jeu inchangé. |
| `header_index_boot::boot_drops_index_entries…` | `slot_store::header_index` est une table globale du processus. Les deux tests du binaire démarrent une `App` chacun : le `load` de l'un remplace la table de l'autre. Seul : 3/3 vert. À deux : 3 rouges sur 6. Pas propre à Windows. | a | Verrou commun aux deux tests. |
| `in_game_menu::screen_shows_the_palette_only_when_palettes_are_live` | Attente périmée : depuis 3af665ab (réglages d'écran par jeu) `in_game_hidden` masque aussi `GameFraming` et `RestoreGameScreen`. Rouge seul, 3/3, sur toute plateforme. | a | Attente mise à jour, liste exacte gardée. |
| `in_game_menu::the_in_game_screen_page_ends_with…` | Attente périmée : `PLAY_SCREEN` finit désormais par `PlayScreenThisGame`. | a | Les quatre lignes sont vérifiées juste avant `PlayScreenThisGame`. |
| `in_game_menu_session` (2 tests) | Navigation par appuis comptés (`Bas, A, A, Bas`), écrite pour un ancien ordre du menu ; elle arrive sur `Settings` ou `ExitGame`. Rouge seul, 3/3. | a | Navigation par recherche de la ligne, comme `go_to` de `in_game_menu.rs`. |
| `app::the_game_does_not_draw_during_the_insert` | Course : l'animation avance en temps simulé (43 images), le cœur charge en temps réel. Cœur pas prêt à l'image 43 : la dalle vide s'allume pendant `Inserting` et le test la prend pour le jeu. | a | L'horloge simulée attend le signal « cœur prêt », puis une attente bornée du premier affichage. |
| `art_jobs::carts_run_at_the_same_time` | Pic mesuré par des `sleep(60 ms)` : sous charge un fil démarre après que les autres ont fini. 7 rouges sur 15. | a | Chaque téléchargement attend le signal « trois en cours » : pic exact, sans horloge. |
| `audio::push_blocking_waits_instead_of_discarding` | Le consommateur dort 2 ms entre deux lectures ; le producteur abandonne après 50 ms (`MAX_WAIT`). Sous charge le consommateur arrive trop tard. | a | Le consommateur lit en continu jusqu'à la fin du producteur, sans `sleep`, et les 256 échantillons sont comptés. Reste la limite de 50 ms du produit : le binaire demande la priorité haute (voir `emu`). |
| `audio::a_muted_or_paused_core_does_not_block_on_audio` | `sleep(50 ms)` puis `is_finished()` : sous charge le fil n'a pas encore démarré. | a | Durée mesurée dans l'appel lui-même, meilleure de 5 essais, plus zéro débordement compté. |
| `audio::a_rewinding_core_does_not_report_the_device_as_starved` | `sleep(60 ms)` en espérant que le fil du cœur a vu le retour arrière. | a | Attente bornée du signal réel : `Ring::idle()`, accesseur en lecture ajouté au produit (3 lignes). |
| `rumble::a_buzz_is_cut_off_at_the_longest_the_motor_runs` | Arrondi : le test suppose des pas de 16 ms, l'horloge avance de 16,67 ms. Selon le nombre d'images passées à attendre le cœur (temps réel), la coupure tombe une image plus tôt. | a | L'attendu se calcule sur l'horloge lue après chaque pas ; les deux états doivent avoir été vus. |
| `psp_handoff::a_psp_game_goes_to_ppsspp…` | `SLOT_RUN` est posé dans l'environnement du processus : les deux autres tests du binaire écrivent leur marque `slot-loading` dans le même dossier. Seul : 0/20. À trois : 10 rouges sur 40. | a | Verrou commun, variable retirée en fin de test. |
| `studio_faces::the_worker_answers_with_the_newest` | Attente bornée à 2 s ; sous charge les aperçus prennent plus. 2 rouges sur 6. Le résultat lui-même est déterministe. | a | Attente bornée par une échéance large : c'est une borne de vivacité, pas une course. |
| `emu::a_stalled_display_does_not_stall_the_worker` | Seul rouge de `emu` à priorité haute (6/6, 7 images au lieu de 9 à 14) : le repli sur 60 Hz passe par `Condvar::wait_timeout`, arrondi au pas de l'horloge Windows. | c | Test gardé par `cfg(not(windows))`, raison écrite. |
| `emu` : 7 autres tests de cadence | Mesurent la cadence réelle du cœur. Processeur saturé : 3 à 8 rouges sur 8 passages. Priorité haute : 0 sur 6. | a | Le binaire de test demande la priorité haute au système, Windows seulement (`tests/real_time/mod.rs`). Rien de ce qu'un test attend ou vérifie ne change. |
| `nds_emu::stepping_ahead_overlaps_the_core_with_the_caller` | Trouvé par la suite complète : mesure une durée réelle du fil du cœur (4,4 ms au lieu de moins de 4). | a | Même demande de priorité haute. 0 rouge sur 30. |
| clippy `slot-gfx/src/fbdev.rs` | `Egl::get_config_attrib` et `Egl::lib` ne sont lus que par `kms.rs`, compilé sous unix. | c | `cfg_attr(not(unix), allow(dead_code))` sur ces deux champs. |
| `card/test-psp.sh` | `ln -s` de Git Bash copie au lieu de lier : `[ -L … ]` est faux. Avec `MSYS=winsymlinks:nativestrict` : vert. | a | Le script exporte cette variable (sans effet sous Linux). |

## Tâches

- [x] Inventaire prouvé
- [x] Correctifs des tests (a)
- [x] Gardes Linux (c) et petit correctif produit (b)
- [x] Suite `slot` complète sous Windows : 179 binaires verts sur 180 au premier passage, le rouge restant (`nds_emu`) corrigé ensuite
- [x] Suite `slot-ui` complète : exit 0
- [x] 30 passages de chaque instable pendant d'autres builds : 0 rouge sur 30 pour les sept. Binaire `emu` entier : 3 puis 6 rouges sur 30, NON résolu
- [ ] Clippy (`lint`, `lint:device`, `lint:nds`)
- [ ] Relectures (reviewer, security-reviewer), 2 rounds au plus
- [ ] PR vers `console-build`, CI verte

## Décisions

- 2026-12-22 — Les quatre attentes périmées des menus en jeu sont alignées sur le produit actuel
  sans demander : le changement de produit est voulu (3af665ab et suivants) — si c'était une
  régression du produit, ces tests ne la signalent plus.
- 2026-12-22 — `emu` : priorité haute demandée par le binaire de test plutôt qu'une horloge
  injectée dans le fil du cœur (refonte du cœur d'émulation, hors lot) — si c'est faux, les tests
  de cadence restent instables sur une machine saturée au-delà de ce que la priorité compense.
- 2026-12-22 — Une seule PR : les correctifs sont petits et indépendants, les mêmes relectures
  les couvrent.
- 2026-12-23 — Relectures round 1 : sécurité PASS (1 mineur), code FAIL (1 majeur, 4 mineurs),
  tous corrigés : borne haute rendue à `carts_run_at_the_same_time`, signal réel `Ring::idle()`,
  `same_file` limité aux déplacements de fichiers, test muet sur son propre fil avec échéance.
- 2026-12-23 — `emu` reste instable quand ses 39 tests tournent ensemble sur une machine saturée
  (3/30 puis 6/30) : la priorité haute ne départage pas les tests entre eux. Non prouvé, à
  trancher par l'orchestrateur : horloge injectée dans le fil du cœur (lot à part) ou accepté.
