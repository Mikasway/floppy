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
- [x] Moteur `crates/slot-store/src/library_check.rs` : `check_game` (BIOS, cue, piste, m3u, chd) et `duplicates` (même contenu, noms différents), lecture seule, tests rouge puis vert sur cartes factices
- [x] Message : `crates/slot-ui/src/launch_notice.rs` (texte fr/en, face, deux styles) + bandeau dans le Hud
- [x] Branchement : `App::insert` vérifie, refuse et affiche ; `crates/slot/src/launch_notice_face.rs` pour la texture ; test d'app
- [x] Coût mesuré (test + ligne de journal `slot: launch: checked in … ms`)
- [x] cargo test -p slot-ui complet, slot-store, slot ciblés, clippy
- [x] Rendus et mesures dans art-work/biblio-verif/
- [x] Relectures reviewer + sécurité + design
- [ ] PR vers console-build
- [ ] Capture console (sur accord de l'orchestrateur)

## Décisions

- 2026-12-22 vérification AVANT l'ouverture du cœur, pas après son échec — seule façon de couvrir aussi l'écran noir ; coût : quelques `stat` et une lecture de quelques Ko. Si c'est faux : un jeu jouable serait refusé, d'où des règles strictement prouvées et le doute qui profite au jeu (nom mal encodé, zip illisible : pas de signalement).
- 2026-12-22 une piste audio absente bloque aussi, même si PCSX démarrerait sans musique — demandé par le lot (« piste manquante ») ; coût si faux : un jeu muet mais jouable est refusé jusqu'à ce qu'on remette la piste.
- 2026-12-22 le message est un bandeau au centre, qui s'efface seul ou à la première touche : ni écran, ni bouton, ni réglage.
- 2026-12-22 coût mesuré : 6,3 ms par jeu (cue de 40 pistes + romset Neo Geo, Windows, build de test, PC chargé). Sur console : ligne `slot: launch: checked … ms` à relever à la recette.
- 2026-12-22 FBNeo : un romset qui contient `000-lo.lo`, ou qu'on ne peut pas lister, n'est pas signalé — coût si faux : retour muet comme aujourd'hui pour ce jeu, jamais un jeu jouable refusé.
- 2026-12-22 nom du fichier affiché en capitales, comme la ligne de fichier de l'alarme carte (toast.rs) : la police du bandeau n'a que des capitales en style pixel, et la carte (FAT) ne distingue pas la casse.
- 2026-12-22 plusieurs fichiers manquants : le titre les compte, la ligne nomme le premier — pas de liste, pas d'écran ; la liste entière ira dans la page web (fonction `check_game` prête).
- 2026-12-22 l'encre était 4 px trop bas dans le bandeau (18/14) : face remontée de 2 px, 16/16 mesuré.
- 2026-12-22 au lancement, seul ce qui empêche de démarrer bloque (BIOS, premier disque du .m3u, premier fichier du .cue, en-tête .chd) : une piste de musique ou un disque 2 absents laissent entrer le jeu. `check_game` garde la liste entière pour la page web.
- 2026-12-22 doublons dans leur propre fichier (`duplicates.rs`), sans appelant hors tests : pour la page web.
- 2026-12-22 jeu resté inséré à l'extinction puis bloqué au rallumage : retour à l'étagère avec le message, au lieu d'un écran noir.
- 2026-12-22 tests : slot-ui complet 718/0, slot-store complet 371/0, clippy slot-store exit 0. Suite slot sous Windows : 2 échecs venaient du lot (scale.rs, jeu PS1 factice sans image : `Game.bin` ajouté au banc, 13/13). Restent sous Windows bootlogo ×6, wifi_sp ×3, server_files, romm_conf, header_index_boot (passe seul), emu (horloge), in_game_menu ×2, in_game_menu_session ×2, app `the_game_does_not_draw_during_the_insert` : les 6 derniers rejoués avec la vérification coupée échouent pareil, donc hors lot ; les autres (droits, séparateurs de chemin) non rejoués.
- 2026-12-22 clippy de slot-ui et slot non passé en local : l'espace de travail échoue sous Windows sur `slot-gfx/src/fbdev.rs` (code Linux), la CI tranche.
- 2026-12-22 relectures, 2 tours : reviewer PASS, sécurité PASS, design sans FAIL restant, verdict « NON VÉRIFIÉ » pour les états absents des rendus (pluriel, dossier long, disque .m3u, anglais à 720, fond réel, fondu, fermeture à la touche).
- 2026-12-22 non corrigé, assumé : « or/ou » figé dans la ligne à la création du message ; message BIOS aussi quand le cœur FBNeo manque ; bord bas du bandeau et titre pixel identiques à l'alarme carte (préexistant) ; « Put them in » ne nomme que le premier dossier (inatteignable depuis l'app).
- 2026-12-22 non prouvé : romsets Neo Geo PCB (ms5pcb, svcpcb, kf2k3pcb) non fusionnés sans `000-lo.lo` peut-être refusés à tort ; durée sur console ; comportement réel des cœurs.
