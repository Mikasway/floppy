# Sauvegardes et états fiables (saves-fiables)

Base : console-build c5ed3ecf. Plan validé par l'orchestrateur (task_6fd8179e9318). Merge par l'orchestrateur.
Les `fichier:ligne` ci-dessous sont ceux de la base, avant ce lot.

## Tâches
- [x] Étape A : état des lieux
- [x] B1 `.sav` et reprise écrits indépendamment, `.sav` d'abord, même sans état du cœur
- [x] B2 écriture ratée gardée en mémoire, réessayée, relue si le jeu est relancé
- [x] B3 jamais de `.sav` vide ; copie de côté avant un `.sav` effacé, tronqué ou illisible
- [x] B4 une vieille reprise n'annule plus une sauvegarde plus récente (plantage, synchro, reprise ratée)
- [x] B5 copies de la synchro atomiques
- [x] B6 alarme de carte : jeu, fichier, cause
- [x] Rendus 640/720, normal/pixel, français + anglais 640
- [x] Relectures : security PASS (2 tours), design PASS, reviewer FAIL aux 2 tours, tous ses points corrigés ensuite, sans troisième relecture
- [ ] PR vers console-build

## Étape A — état des lieux

### Où et quand Floppy écrit
| Quoi | Fichier | Format | Code |
|---|---|---|---|
| Sauvegarde du jeu | `Saves/<SYS>/<rom>.sav` | brut, horloge GB collée à la fin | `persist.rs:57`, `slot-retro/src/libretro.rs:1502` |
| Lecture de secours | `<rom>.srm` si pas de `.sav`, RZIP lu | brut ou RZIP | `persist.rs:73` |
| Reprise | `States/<SYS>/<cœur>/<rom>/resume.state` | état brut du cœur | `ring.rs:89` |
| États du joueur | même dossier, `AAAA-MM-JJ_hh-mm-ss.state` + `.png`, 10 au plus | état brut | `ring.rs:42` |
| PSP | `Saves/PSP/SAVEDATA`, `PPSSPP_STATE` | ceux de PPSSPP | `card/System/external/psp.sh:63` |
| Neo Geo (Geolith), NDS (melonDS) | le cœur écrit lui-même dans `Saves/NeoGeo`, `Saves/NDS` | celui du cœur | `core.rs:167`, `core.rs:172` |

- Moments : `.sav` chaque minute et reprise toutes les 5 min (`app.rs:113`, `app.rs:117`), éjection (`app.rs:10626`), veille et capot (`app.rs:10732`), appui sur Marche (`app.rs:6473`), batterie critique et arrêt (`app.rs:15548`), arrêt du programme (`frontend.rs:1739`).
- Plantage ou coupure : rien n'est écrit à ce moment ; on retrouve le `.sav` d'au plus 1 min et la reprise d'au plus 5 min.
- `atomic_write` est déjà bon : fichier temporaire, sync, renommage, sync du dossier (`slot-store/src/atomic.rs:8`) ; les restes sont balayés (`atomic.rs:62`).

### Ce qui protège déjà
- Alarme rouge si une écriture rate ou si la carte passe en lecture seule (`app.rs:8424`), journal hors carte (`card_log.rs`), réparation SELECT + START.
- Sauvegarde ou reprise refusée par le cœur, ou illisible : jamais réécrite (`app.rs:16504`, `session.rs:738`).
- Synchro entre consoles : jamais pendant un jeu, l'ancienne copie va dans `Backups/sync/<date>/` (`sync/files.rs:256`) ; si les deux ont changé, la plus récente gagne sans le dire au joueur (`sync/session.rs:176`).
- RomM : jeux et étiquettes seulement, **aucune** sauvegarde (`romm/`).
- PSP : état réservé écrit à Éjecter, consommé au chargement, refusé si SAVEDATA est plus récent (plan `psp-pause-auto-state.md`).

### Compatibilité RetroArch Android
Sources lues : cœurs aux commits épinglés du `taskfile.yml` pour mGBA, gpSP, Gambatte ; `master` du 2026-12-22 pour les autres, RetroArch `tasks/task_save.c`, `config.def.h`. La version exacte des cœurs repris de l'archive de base (`tools/make-release.sh:107`) n'est notée nulle part : **non prouvé**.

Écarts communs à tous les cœurs libretro :
1. Sauvegarde : Floppy écrit `.sav`, RetroArch `.srm`. Le contenu est le même ; renommer suffit, sauf l'horloge.
2. Retour : Floppy lit un `.srm` seulement s'il n'y a **pas** de `.sav`. Un `.srm` plus récent posé à côté est ignoré sans message.
3. Dossier : RetroArch range par cœur (`DEFAULT_SORT_SAVEFILES_ENABLE true`), Floppy par système.
4. Horloge GB/GBC : Floppy la colle à la fin du `.sav`, RetroArch la met dans un `.rtc` à part. RetroArch ignore les octets en trop : la sauvegarde passe, l'heure non. Retour : le `.rtc` n'est pas lu.
5. États : Floppy écrit l'état brut, RetroArch l'enveloppe (`RASTATE1`) et le compresse par défaut (RZIP). RetroArch relit un état brut ; Floppy ne relit **pas** un état RetroArch. Noms différents : `<rom>.state`, `.state1`, `.state.auto`.
6. États : même cœur et version proche exigés dans les deux sens.

| Cœur | Sauvegarde après renommage | État Floppy → RetroArch | État RetroArch → Floppy |
|---|---|---|---|
| mGBA (13 correctifs), gpSP (2), Gambatte (1) | oui, horloge GB à part | probable, pas essayé | non (enveloppe) |
| Snes9x, Snes9x 2005, FCEUmm, Nestopia, Genesis Plus GX, PCSX | oui (PS1 : carte mémoire 1) | probable, version à vérifier | non (enveloppe) |
| Geolith | fichiers écrits par le cœur, à copier tels quels | non étudié | non |
| PPSSPP | même `SAVEDATA` | PPSSPP seulement, même version | idem |
| DSperate | `.sav` brut | n'existe pas dans RetroArch | non |
| melonDS | `.sav` écrit par le cœur | non étudié | non |

`slot-for-android` écrit des `.srm` par cœur et demande quoi garder quand une sauvegarde a changé dehors alors qu'une reprise existe (`CHANGELOG.md`, « SAVE FOLDER »). C'est le modèle du lot « deux sauvegardes ».

### Trous trouvés
| # | Cas | Gravité | Suite |
|---|---|---|---|
| T1 | La reprise s'écrit avant le `.sav` et son échec l'annule (`persist.rs:31`). Carte presque pleine : la reprise de plusieurs centaines de Ko ne passe pas, le `.sav` de 32 Ko n'est même pas tenté | perte | B1 |
| T2 | Le cœur ne rend pas d'état : l'éjection et l'arrêt n'écrivent pas non plus le `.sav` (`app.rs:10633`, `app.rs:15636`) | perte ≤ 1 min | B1 |
| T3 | Éjection ratée : le jeu est fermé et la progression disparaît, sans nouvel essai | perte | B2 |
| T4 | L'éjection réussie d'un **autre** jeu éteint l'alarme du premier (clé `eject`, `app.rs:10670`) | silencieux | B2 |
| T5 | L'état de Gambatte, Snes9x, Snes9x 2005, FCEUmm et Nestopia contient la sauvegarde. Après une coupure, une reprise de 5 min remet l'ancienne, réécrite dans le `.sav` une minute plus tard. mGBA, gpSP et PCSX : non concernés | perte silencieuse | B4 |
| T6 | Même effet quand la synchro apporte une sauvegarde plus récente (`sync/files.rs:246`) : l'ancienne revient, puis repart vers l'autre console | perte silencieuse | B4 |
| T7 | Un `.sav` vide, effacé ou tronqué remplace le bon sans copie ; un `.sav` illisible aussi (`persist.rs:59`) | perte | B3 |
| T8 | Copies de secours et base de synchro faites par `fs::copy`, ni atomiques ni synchronisées (`sync/files.rs:206`, `:299`) | copie tronquée | B5 |
| T9 | Charger un vieil état du joueur sur ces mêmes cœurs remet l'ancienne sauvegarde ; Undo dure 30 s | sans copie | lot suivant |
| T10 | Fichier posé à la main (PC, `.srm`) plus récent que la reprise | silencieux | lot suivant |
| T11 | Page web : envoyer ou supprimer une sauvegarde ne garde pas de copie (`server/games.rs:690`) | action voulue | lot suivant |
| T12 | Une écriture ratée gardée en mémoire est perdue si la console s'éteint, répare la carte, passe à PPSSPP ou redémarre après une mise à jour. Jeu renommé sur la page web pendant l'attente : sa sauvegarde refusée va dans `Backups/saves` sous l'ancien nom (la toute première s'écrit sous l'ancien nom) | alarme visible | lot suivant |

## Décisions
- 2026-12-22 T1, T2, T5, T6 passent avant l'alarme : pertes que le joueur ne voit pas.
- 2026-12-22 T5 : quand un `.sav` déjà présent change, la reprise est écrite dans la foulée. Un `.sav` changé 3 minutes de suite = jeu qui écrit sans arrêt : la reprise attend alors les 5 min ou la première minute calme. Rejeté : remettre le `.sav` par-dessus la reprise, car des jeux NES, SA-1 et Super FX se servent de cette mémoire pour tourner. Coût si faux : une écriture de reprise de plus par sauvegarde en jeu ; un jeu qui écrit sans arrêt garde la limite de 5 min.
- 2026-12-22 T6 : à l'arrivée d'une sauvegarde synchronisée, la reprise est renommée `resume-before.state` (une seule par jeu et par cœur). Coût si faux : le jeu démarre à l'écran titre au lieu de reprendre.
- 2026-12-22 garde-fou T7 : on met de côté, on ne refuse pas. Un refus avait bloqué de vraies sauvegardes mGBA (8e40e3f2).
- 2026-12-22 une écriture ratée est réessayée toutes les 10 s, à chaque écriture suivante du même jeu et avant l'arrêt. Elle est gardée en mémoire seulement (T12). Coût si faux : perdue à l'extinction, alarme allumée.
- 2026-12-22 alarme : une ligne de plus, « jeu.sav : cause ». Un nom trop long est coupé, jamais la cause. Titre français raccourci en « Écriture SD impossible » : l'ancien perdait « carte SD » en police normale.
- 2026-12-22 relecture 1 : ce qui arrive d'ailleurs (synchro, page web, PC) gagne sur ce qui est gardé en mémoire ; la sauvegarde gardée va dans `Backups/saves`. La synchro attend qu'il ne reste rien à écrire. Coût si faux : la progression refusée par la carte est dans la copie, pas dans le jeu.
- 2026-12-22 relecture 1 : langue et pixel ne relancent pas Floppy tant qu'une sauvegarde attend en mémoire ; les textes déjà dessinés changent au prochain démarrage.
- 2026-12-22 relecture de l'orchestrateur : une sauvegarde qui a cédé la place reste en mémoire et l'alarme allumée tant que `Backups/saves` ne l'a pas reçue ; rien n'est écrasé sans copie quand la carte était illisible au moment de l'échec ; « reprise en retard » se retient par cœur, plus par jeu.
- 2026-12-22 `Saves/<console>` devenu un fichier (carte abîmée) : Linux rend ENOTDIR, Windows NotFound. Laissé en erreur de lecture : l'écriture échoue aussi, la sauvegarde est gardée, et ce qui apparaît ensuite est copié avant d'être remplacé.

## Préexistants à reprendre (hors lot)
- `persist.rs` `unrzip` : décompression sans borne, un `.sav` RZIP hostile venu de la synchro épuise la mémoire.
- `Backups/sync` jamais purgé.
- `session.rs` `card_read` : une lecture ratée laisse l'alarme jusqu'au redémarrage.
- Non prouvé : `sync/files.rs` `allowed` accepte un nom finissant par un point, que FAT pourrait confondre avec `auth.json`.

## Preuves
- Tests ajoutés après la relecture 1 (reprise refusée après sa sauvegarde, synchro ou suppression pendant l'attente, ancien `.sav` illisible, deux sauvegardes à une minute).
- 8 tests rouges sur la base, verts ici : T1, T2, T3, T5, T6, `.sav` vide, `.sav` illisible, `.sav` vide à côté d'un `.srm`.
