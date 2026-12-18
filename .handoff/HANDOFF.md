# Floppy — Handoff

## REPRENDRE ICI — 2026-12-18

Lot « étiquettes 3 » terminé et mergé. Aucune PR ouverte de notre fait, aucun worker en vol. Prochain pas : choisir un suivi dans §4 (rien n'est lancé).

### 1. État global
- **Dépôts** : Floppy = github.com/Mikasway/floppy, base de dev `console-build` (tête vérifiée 2026-12-18 : `9713790`, #14). floppy-art = github.com/Mikasway/floppy-art, base `main` (`478160a`, #5).
- **CI Floppy** : un seul check « clippy, host, device and RG DS+ », sur les PR uniquement (~1 min 30). **Elle ne lance aucun test.** Après un merge, lancer soi-même `cargo test -p slot-ui` (toutes cibles) sur la base.
- **Orca** : run `run_727373b76076` (« étiquettes 2/3 »), toutes les tâches terminées, workers libérés.
- **Worktrees actifs** (`C:/GITHUB/LOCAL-PROJETS/wt/…`, `Floppy/.claude/worktrees/…`) : `console-build-merge`, `ds-shell-photo`, `fix-red-tests`, `nds-card-photo`, `neogeo-label`, `ps1-disc-photo`, `windows-build-fix`, `.claude/worktrees/nes-label-cache-2914ca` — **pas à nous, NE PAS TOUCHER**. `wt/handoff` = ce fichier (à supprimer après merge).
- **Checkouts principaux** `C:/GITHUB/LOCAL-PROJETS/Floppy` (sur `main`, fichiers modifiés non à nous) et `C:/GITHUB/LOCAL-PROJETS/floppy-art` = coordination, jamais de dev.
- **Console de test** : de retour après redémarrage manuel ; binaire installé = binaire d'origine (md5 vérifié par le worker label-bounds).

### 2. Livré dans la vague (étiquettes 3)
- **floppy#11 label-bounds** (`f6ad1cf`) : téléchargement d'art plafonné à 16 MiB (dépassement = item manquant, pas « Offline ») ; webp refusé avant décodage > 8192 px de côté ou > 16 Mpx ; `label_shape` : open O_NONBLOCK + fstat is_file, stat au plus toutes les 5 s (`RECHECK`). Piège : a cassé `tests/snes_label_mould.rs` (le worker n'avait lancé que `--lib`) → corrigé par #14.
- **floppy#12 label-molds** (`0cf221e`) : moule NES/Famicom et Mega Drive/MD japonaise choisi d'après le ratio du scan (bandes NES 0,50–0,68 · Famicom 1,5–4,0 · MD 1,15–1,30 · MD JP 1,30–1,36) ; scan occidental sur nom japonais → cartouche occidentale neutre.
- **floppy#14** (`9713790`) : le cas `a_replaced_scan_is_read_again` devient un test unitaire de `label_shape.rs` qui fait expirer le délai via `dims_in` privé. Zéro code produit.
- **floppy-art#5** (`478160a`) : 306 orphelins supprimés (19 quasi-doublons + 287 logos, 16,6 Mo). **Les 2557 étiquettes non référencées (catégorie B, 156 Mo) sont gardées exprès** — décision humaine. `convert.py` les réécrirait s'il est relancé.
- Ledgers des lots (non commités, archivés) : `C:/GITHUB/LOCAL-PROJETS/art-work/ledgers/{label-bounds,label-molds,orphans,fix-snes-mould}.md`. Inventaire orphelins : `C:/GITHUB/LOCAL-PROJETS/art-work/orphans/out/orphans.tsv`.
- **Hors nous** : 7 commits « umd card photo » ont été poussés en direct sur `console-build` (6d28024) pendant la vague, sans PR — signalé à l'humain, non corrigé.

### 3. Incidents
- **Console injoignable ~45 min** (SSH 2222 mort, ping OK, ni OOM ni reboot) après la suite `slot` lib complète lancée d'un coup sur l'appareil. Cause probable : un test unitaire qui pilote les vrais outils Wi-Fi (`crates/slot/src/wifi/sp.rs`, wpa_cli/ip). **Réflexe** : sur console, uniquement des groupes filtrés (`art::`, `label`…), jamais la suite `slot` entière. Mémoire : `floppy-console-slot-tests-wifi`.
- **Test rouge arrivé sur console-build après merge** (#11). Cause : vérif `--lib` seulement + CI sans tests. **Réflexe** : brief worker = « `cargo test -p slot-ui` toutes cibles, exit 0 » ; après deux merges qui touchent le même fichier, relancer les tests sur la base fusionnée.

### 4. Décisions en attente de l'humain (suivis, rien de lancé)
1. **Lectures non bornées restantes** : JPEG de `make.rs` (as_png), PNG LaunchBox `cart_photos.rs:439`, `fs::read` sans is_file ni plafond dans `slot-ui art.rs:69`, `label_cache.rs:84/:296`, `jobs.rs:483/:655/:714`, `make.rs:146/:163`. Reco : un lot « label-bounds 2 ».
2. **Test `slot` qui coupe le Wi-Fi sur la console** : l'identifier et le gater (ignore hors host). Reco : oui, petit lot, avant tout nouveau test sur console.
3. **Recadrages photos MD LaunchBox autour du ratio 1,30** (`cart_photos.rs:90,101`) : peuvent basculer de moule.
4. **Nom US + scan Famicom sans `famicom.tsv`** → cartouche Famicom noire.
5. **Bulls vs Blazers** : étiquette retournée à 180° dans floppy-art (signalé, non corrigé).
6. **Tests préexistants `art_jobs` / `bare_face` / `opening_aspect`** : jamais vérifiés (non compilables en cross, CI sans tests). Depuis #10 (slot compile sous Windows), on peut peut-être les lancer en local.
7. Dette : décodage JPEG sans borne ; aperçu Studio choisit encore le moule par le nom.

### 5. Gestes humains attendus
- Merger la PR de ce handoff (branche `claude/handoff-4fc6`).
- Si la console redevient injoignable en SSH : redémarrage manuel.

### 6. Pipeline opératoire
- 1 tâche = 1 branche `claude/<slug>-<rand>` depuis `origin/console-build` (floppy-art : `origin/main`) dans `C:/GITHUB/LOCAL-PROJETS/wt/<slug>` (floppy-art : `floppy-art-wt/<slug>`). Garde-fou : `cd "<worktree>" && git …` ; jamais `add -A`, `stash`, `rebase -i`.
- Sous Orca : `"$ORCA_CLI_COMMAND" orchestration worker-start --worktree current --agent claude --model claude-opus-5-5 --effort high --spec-file …` (le worker crée lui-même son worktree git). `orca` n'est pas dans le PATH bash.
- Worker → preuve rouge → fix → `cargo test -p slot-ui` complet → reviewer (Opus) + security-reviewer (Sonnet), 2 rounds max → commit local `-c user.name=Claude -c user.email=noreply@anthropic.com` + trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` → ledger `.claude/plans/<slug>.md` non commité → **demander** push/PR/merge → rebase sur la base → PR squash → CI verte → merge → worker-release, worktree + `target/` supprimés, ledger copié dans `art-work/ledgers/`.
- La crate `slot` : compile sous Windows depuis #10 (à confirmer) ; clippy aarch64 en cross pour les cibles device. cargo = `~/.cargo/bin` (absent du PATH bash par défaut).
- Tests console : `tools/lab/qa.sh` détaché (Floppy coupe le Wi-Fi en jeu), verrou `/tmp/claude-tests.lock`. Jamais `ps w`. Ne jamais afficher `screenscraper.txt`.
- Jamais d'infra dans un commit/PR. Pas de nouvelle console. Images ScreenScraper CC BY-NC-SA ; romhacks exclus.

### 7. Outillage & configuration
- Plugin MyClaude 0.9.16 (doctrine, hooks budget/sortie). Orca : workers structurés, `check --wait` peut sortir en `runtime_unavailable` après un redémarrage d'Orca → `worker-read` pour la vivacité.

### 8. Références externes
- Mémoire projet : `C:/Users/Mikasway/.claude/projects/C--GITHUB-LOCAL-PROJETS/memory/MEMORY.md`.
- Captures label-molds : `C:/Users/Mikasway/AppData/Local/Temp/label-molds/shots/{before,after}-*.png` (temporaire).
