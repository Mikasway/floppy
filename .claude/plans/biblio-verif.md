# biblio-verif — dire ce qui empêche un jeu de démarrer

Base console-build d35752aa. Branche claude/biblio-verif-3aba. Proposition 04 de art-work/outsiders/floppy-ajouts.md, version retenue par l'orchestrateur : un moteur pur, UN message au lancement, rien d'autre.

## État des lieux (base d35752aa)

Aujourd'hui aucun de ces cas n'est vérifié avant le lancement.

- Lancement : `App::insert` (crates/slot/src/app.rs:10508) passe en `Phase::Inserting` sans rien regarder du jeu. Le cœur s'ouvre dans un fil (`Session::spawn_core`, crates/slot/src/session.rs:627).
- Échec du cœur : `CoreState::Failed` → `App::on_core_failed` (session.rs:620, app.rs:8752) → `refuse_out` (app.rs:8761) : la cartouche ressort, sans un mot. La cause n'est écrite que dans le journal (`core refused …`, crates/slot-retro/src/libretro.rs:1340).
- BIOS : dossier `BIOS/` (crates/slot/src/root.rs:109). Seule lecture avant ouverture : `neo_geo_bioses` (crates/slot-store/src/neo_geo.rs:114), qui ramène le choix AES / UniBIOS à Auto s'il manque (crates/slot/src/core.rs:234). Rien si `neogeo.zip` et `aes.zip` manquent tous les deux : le cœur refuse, retour muet. Cas FBNeo sans cœur nommé : retour muet aussi (session.rs:725).
- `.cue` : jamais lu par Floppy. Le chemin va tel quel au cœur (`content_needs_path`, libretro.rs:712). Fichier de données absent : le cœur refuse, retour muet ; piste audio absente : selon le cœur, jeu sans musique ou écran noir.
- `.m3u` : lu seulement pour masquer les disques listés (crates/slot-store/src/m3u.rs:16). Une liste dont le premier disque manque ne masque rien (m3u.rs:48) mais reste lançable : retour muet.
- `.chd` : jamais ouvert par Floppy. En-tête illisible : le cœur refuse, retour muet. Sur PSP le jeu part à PPSSPP (app.rs:10571) qui revient à l'étagère.
- Doublons : seul « même nom en fichier et en .zip » est fusionné (crates/slot-store/src/scan.rs:140 et suite). Rien sur le contenu.

## BIOS réellement requis (sources)

Seuls ces cas bloquent. Tout le reste est facultatif et n'est jamais signalé.

| Système, cœur | Fichier | Dossier | Source |
|---|---|---|---|
| Neo Geo, Geolith (.neo) | `aes.zip` ou `neogeo.zip` | `BIOS/` | docs.libretro.com/library/geolith (« Required for AES mode » / « Required for MVS ») ; README.md:259 |
| Neo Geo, FBNeo (.zip) | `neogeo.zip` | dossier du jeu, `BIOS/fbneo/` (conseillé) ou `BIOS/` | README du cœur (libretro/FBNeo src/burner/libretro/README.md, ordre de recherche) ; README.md:255 ; core.rs:245 |
| NES, FCEUmm ou Nestopia, jeu `.fds` | `disksys.rom` | `BIOS/` | docs.libretro.com/library/fceumm et /nestopia (« Required for Famicom Disk System emulation ») |

Facultatifs, donc jamais signalés : PS1 PCSX ReARMed (BIOS HLE de repli, docs.libretro.com/library/pcsx_rearmed ; core.rs:399), NDS melonDS (bios7/bios9/firmware « Optional »), DSperate (FreeBIOS), Genesis Plus GX cartouches, GB/GBC/GBA (site/docs/guide/playing.md:75), SNES, PSP.
FBNeo : un romset qui contient lui-même `000-lo.lo` (fichier du BIOS, déjà pris comme marqueur par neo_geo.rs:121) n'est pas signalé (README.md:255 « sauf si ton romset inclut déjà le BIOS »).
En-tête CHD : mamedev/mame src/lib/util/chd.h — `MComprHD`, longueur à l'octet 8, version à l'octet 12, gros-boutiste ; longueurs V1 76, V2 80, V3 120, V4 108, V5 124.

## Plan

- [x] Worktree, état des lieux
- [ ] Moteur `crates/slot-store/src/library_check.rs` : `check_game` (BIOS, cue, piste, m3u, chd) et `duplicates` (même contenu, noms différents), lecture seule, tests rouge puis vert sur cartes factices
- [ ] Message : `crates/slot-ui/src/launch_notice.rs` (texte fr/en, face, deux styles) + bandeau dans le Hud
- [ ] Branchement : `App::insert` vérifie, refuse et affiche ; `crates/slot/src/launch_notice_face.rs` pour la texture ; test d'app
- [ ] Coût mesuré (test + ligne de journal `slot: launch: checked in … ms`)
- [ ] cargo test -p slot-ui complet, slot-store, slot ciblés, clippy
- [ ] Rendus et mesures dans art-work/biblio-verif/
- [ ] Relectures reviewer + sécurité + design
- [ ] PR vers console-build
- [ ] Capture console (sur accord de l'orchestrateur)

## Décisions

- 2026-12-22 vérification AVANT l'ouverture du cœur, pas après son échec — seule façon de couvrir aussi l'écran noir ; coût : quelques `stat` et une lecture de quelques Ko. Si c'est faux : un jeu jouable serait refusé, d'où des règles strictement prouvées et le doute qui profite au jeu (nom mal encodé, zip illisible : pas de signalement).
- 2026-12-22 une piste audio absente bloque aussi, même si PCSX démarrerait sans musique — demandé par le lot (« piste manquante ») ; coût si faux : un jeu muet mais jouable est refusé jusqu'à ce qu'on remette la piste.
- 2026-12-22 le message est un bandeau au centre, qui s'efface seul ou à la première touche : ni écran, ni bouton, ni réglage.
