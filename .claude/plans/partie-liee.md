# Lot « partie-liee » — protéger la partie liée

Base `console-build` = d35752aa. Branche `claude/partie-liee-3a14`. Proposition 13 de
`art-work/outsiders/floppy-ajouts.md`. Plan validé par le propriétaire (GO du 22/12), pas de question.

## 1. État des lieux (d35752aa, chemins depuis `crates/`)

### Comment Floppy fait la partie liée

Deux mécanismes, choisis par le cœur (`slot/src/session.rs:371-376`).

- **Câble mGBA (GB, GBC, GBA)** : `EmuHandle::begin_cable` (`slot/src/emu.rs:326`). Chaque console fait
  tourner les DEUX machines dans un seul cœur (`run_frame_linked`, `slot/src/emu.rs:899`) et n'échange
  que les boutons, image par image, avec 3 images de retard (`slot/src/cable.rs:5`, `:115-158`).
  L'hôte (joueur 0) envoie son état entier (`slot/src/emu.rs:1148-1158`). L'invité (joueur 1) le
  restaure et joue donc **le jeu de l'hôte** (`slot/src/emu.rs:753-770`). Un état « paire » `SLK1`
  porte les deux machines ; la carte ne reçoit que celle du joueur (`slot/src/link_state.rs:7-27`,
  `slot/src/emu.rs:633-644`).
- **Paquets gpSP (GBA : Pokémon, Advance Wars, adaptateur sans fil)** : `begin_link`
  (`slot/src/emu.rs:318`, `:1133-1141`). Chaque console garde SON jeu et SA sauvegarde ; le cœur
  émule le port série et Floppy transporte ses paquets (`slot/src/emu.rs:776`, `:1234-1241`).
  Choix câble ou sans fil par jeu : `slot/src/link_kind.rs:23-52`.
- Rôles : hôte = client 0, invité = client 1 (`slot/src/app.rs:5183-5187`), badge Hôte / Invité et
  badge « cassé » (`slot-ui/src/hud.rs:113-146`).
- Transport : point d'accès Wi-Fi de l'hôte, TCP (`slot/src/link_net.rs`, `slot/src/link_radio.rs`).
- Guide utilisateur : `site/docs/guide/linking.md`.

### Ce qui arrive à la sauvegarde de chaque joueur

| Moment | Hôte (câble) ou joueur gpSP | Invité (câble) |
| --- | --- | --- |
| Pendant le lien | Sauvegarde vérifiée une fois par minute, état de reprise toutes les 5 min (`slot/src/app.rs:114`, `:118`, `:8438`, `:15699-15721`) | Rien n'est écrit : sauvegarde et reprise marquées « refusées » après la restauration de l'état de l'hôte (`slot/src/emu.rs:766-767`, `slot/src/app.rs:16590-16601`, `:15656-15659`) |
| Le lien tombe | Badge cassé 2 s puis fin de session, **sans message** (`slot/src/app.rs:5137-5146`, `:8513-8517`) ; l'émulateur coupe (`slot/src/session.rs:321-329`, `slot/src/emu.rs:1177-1189`). Aucune écriture immédiate : la sauvegarde attend la minute suivante | Idem, puis rechargement de son propre jeu depuis la carte (`slot/src/app.rs:5835-5842`, `slot/src/session.rs:771-780`) |
| L'ami termine | Message « Your friend unplugged » (`slot/src/app.rs:5160-5170`) | Idem |
| Charger un état, annuler un chargement | Refusés pendant le lien (`slot/src/app.rs:5100-5102`, `:15750-15753`, `:16484-16490`) | Idem |
| Rembobiner, avance rapide | Refusés pendant le lien (`slot/src/app.rs:5075-5079`, `:5104-5110`) | Idem |
| Quitter pendant un échange | Éjection, capot, alimentation : le lien finit puis écriture complète (`slot/src/app.rs:10719-10735`, `:15532-15534`, `:6477-6480`, `:10650-10683`) | Rien n'est écrit (sauvegarde refusée) |

### Protections déjà en place (PR 46 et avant)

- Écriture atomique : fichier temporaire, `sync`, renommage (`slot-store/src/atomic.rs:8-19`, `:64-70`).
- Sauvegarde vide jamais écrite ; une sauvegarde qui en perdrait une autre (vierge, tronquée,
  illisible) met l'ancienne dans `Backups/saves` d'abord (`slot/src/persist.rs:65-111`,
  `slot/src/save_backup.rs:56-64`).
- Écriture refusée par la carte : gardée en mémoire, réessayée, relue au prochain lancement ; ce
  qu'un autre appareil a mis sur la carte gagne et l'ancienne part en copie
  (`slot/src/held_saves.rs:1-4`, `:123-175`, `:196-227`).
- La sauvegarde s'écrit avant l'état de reprise ; une reprise plus vieille que la sauvegarde est
  écartée (`slot/src/persist.rs:25-37`, `slot/src/held_saves.rs:154-173`, `:255-260`).
- L'invité du câble ne réécrit jamais ses fichiers avec le jeu de l'hôte : test
  `slot/tests/cable_session.rs:93-141`.
- Rembobinage : aucun instantané pris pendant un lien câble (`slot/src/emu.rs:977-983`).
- Images anticipées coupées dès qu'un lien existe (`slot/src/emu.rs:812-816`).

### Risques de perte, par gravité

1. **[Grave] L'invité peut écrire un jeu abîmé sur sa propre sauvegarde.** Les drapeaux « refusé »
   ne sont posés qu'après une restauration réussie (`slot/src/emu.rs:759-767`). Si le cœur refuse
   l'état de l'hôte après l'avoir appliqué en partie, la mémoire de l'invité est mélangée mais reste
   « de confiance » : la sauvegarde automatique et l'éjection l'écrivent sur la carte.
2. **[Grave] Rembobiner après une partie gpSP ramène dans la partie liée.** Les instantanés
   continuent pendant un lien par paquets (`slot/src/emu.rs:978-983` ne coupe que le câble). Le lien
   fini, le rembobinage est de nouveau permis (`slot/src/app.rs:5075-5079`) et remonte avant un
   échange déjà enregistré chez l'ami : Pokémon dupliqué d'un côté, perdu de l'autre à la prochaine
   sauvegarde en jeu. Même chose pour l'hôte du câble avec les instantanés d'avant le lien.
3. **[Grave] Annuler un chargement ou une remise à zéro juste après le lien.** L'offre survit au
   lien (30 s, `slot/src/app.rs:139`, test `slot/tests/link_session.rs:248-275`) : le lien fini, elle
   ramène un état d'avant la session.
4. **[Moyen] Fenêtre d'une minute après un échange.** La sauvegarde en jeu n'atteint la carte qu'au
   prochain passage de la minute (`slot/src/app.rs:114`, `:8438`). Batterie vide ou plantage dans
   cette minute : l'échange est acquis chez l'ami et perdu ici. La coupure du lien n'écrit rien.
5. **[Moyen] Aucune copie d'avant session.** Si l'échange tourne mal dans le jeu lui-même, rien ne
   permet de revenir à la sauvegarde d'avant. `Backups/saves` ne reçoit que les cas vierge, tronqué
   ou illisible (`slot/src/persist.rs:80-94`).
6. **[Faible] La coupure ne dit rien.** Perte de lien = badge cassé puis plus rien
   (`slot/src/app.rs:8513-8517`) ; le joueur ne sait ni la cause ni l'état de sa sauvegarde.

Non vérifié sur le code des cœurs (sources non présentes dans le dépôt, seulement des correctifs
`cores/mgba/*.patch`, `cores/gpsp/*.patch`) : si un état mGBA ou gpSP restauré ramène aussi la
mémoire de sauvegarde. Les fermetures ci-dessous ne dépendent pas de la réponse.

## 2. Réalisation

### (a) Fermer les chemins de perte

- [x] a1. Invité : poser « sauvegarde refusée » et « reprise refusée » AVANT de tenter la restauration
  de l'état de l'hôte (`slot/src/emu.rs`). Test rouge puis vert : cœur dont `unserialize` échoue en
  abîmant la mémoire de sauvegarde ; l'invité ne doit plus être de confiance.
- [x] a2. Le rembobinage ne traverse jamais une partie liée : bande vidée au début ET à la fin de tout
  lien (câble et paquets), aucun instantané pris pendant (`slot/src/emu.rs`, `slot/src/rewind.rs`).
  Test rouge puis vert au niveau `EmuHandle` avec un pair simulé.
- [x] a3. L'offre « annuler le chargement / la remise à zéro » tombe au début d'un lien
  (`slot/src/app.rs`). L'offre « annuler la sauvegarde d'état » reste (elle ne touche pas le jeu).
  Le test existant `a_live_session_refuses_to_undo_a_load` est adapté : plus rien à annuler.
- [x] a4. Copie d'avant session : au début du lien, écriture immédiate de la sauvegarde courante puis
  copie du fichier de la carte dans `Backups/link/<date>/Saves/<console>/<jeu>.sav`
  (`slot/src/save_backup.rs::keep`). Une par session. Fichier neuf `slot/src/link_save.rs`.
- [x] a5. Pendant un lien, la sauvegarde est vérifiée toutes les 5 s au lieu de 60 s (écrite seulement
  si elle a changé). À la fin du lien, écriture immédiate de la sauvegarde et de l'état de reprise.
  Invité du câble : toujours rien d'écrit.

Choix pour états et rembobinage pendant le lien : ils restent **coupés** (déjà le cas), parce
qu'aucun des deux cœurs ne sait resynchroniser le pair après un saut dans le temps ; les rendre
« sûrs » demanderait un protocole de resynchronisation impossible à prouver avec une seule console.

### (b) Message à la coupure

- [x] b1. Perte du lien : message « The cable came loose » (câble) ou « Lost the connection » (sans
  fil), aujourd'hui muet. Ami qui termine : « Your friend unplugged » (existant).
- [x] b2. Seconde ligne « Your save is safe » seulement quand c'est vérifié : joueur dont la
  sauvegarde vit (hôte, gpSP) = écriture de fin de lien réussie et relue identique sur la carte ;
  invité du câble = fichier de la carte identique à celui du début de session. Sinon la cause seule
  (l'alarme carte de la PR 46 dit le reste).
- [x] b3. Français, gabarits de traduction (`locales/`), guide `site/docs/guide/linking.md`.
- [x] b4. Rendus CPU avant/après dans `art-work/partie-liee/` (640 et 720, normal et pixel, français ;
  anglais en 640), `mesures.txt`.

### (c) Qualité du lien et rôle

- Rôle : déjà affiché par le badge Hôte / Invité (`slot-ui/src/hud.rs:113-146`). Rien à ajouter.
- Qualité : **écartée**. Aucune mesure n'existe pour le lien par paquets ; le câble ne compte que
  ses images en attente. Un indicateur demande une mesure commune (nouveau message de protocole,
  donc même version des deux côtés), un dessin de badge en plus et des seuils qu'une seule console
  ne permet pas de régler. Le badge cassé couvre déjà « le lien ne répond plus ».

### Vérification

- [ ] `cargo test -p slot-ui` complet, `cargo test -p slot` complet, `cargo test -p slot-store` si touché.
- [ ] Relectures : reviewer (fable) + security-reviewer (opus) + design-reviewer (fable), 2 rounds max.
- [ ] PR vers `console-build`, corps sans ligne Design, pas de merge.

### Non prouvé (une seule console)

- Partie réelle à deux consoles : coupure Wi-Fi en plein échange, comportement des vrais cœurs mGBA
  et gpSP à la coupure. Le pair est simulé dans les tests.
- Durée de l'écriture de fin de lien sur carte SD réelle.

## Décisions

- 2026-12-22 états et rembobinage restent coupés pendant le lien — pas de resynchronisation
  prouvable — si faux : confort en moins, aucune perte.
- 2026-12-22 qualité du lien écartée — pas de mesure commune ni de preuve à une console — si faux :
  un lot de suivi avec deux consoles.
- 2026-12-22 copie d'avant session dans `Backups/link`, jamais purgée par Floppy (≤ 128 Ko par
  session) — si faux : place carte grignotée lentement, purge à prévoir.
- 2026-12-22 une sauvegarde vierge (jamais écrite par le jeu) n'est jamais dite « intacte » — il n'y a rien à
  protéger — si faux : une ligne en moins, aucune perte.
- 2026-12-22 la copie d'avant session ne prend que le `.sav` ; un jeu dont la carte ne porte qu'un `.srm`
  identique n'a pas de copie — si faux : copier aussi le `.srm` dans un lot de suivi.
- 2026-12-22 lignes du toast posées une par une (`stacked`), pas par `fit_even` qui coupe à largeur égale —
  si faux : la cause et « Your save is safe » se mélangeraient sur une ligne.

## Round 1 (relectures sur 07a96ad9 : sécurité FAIL, code FAIL, design PASS)

- [x] F1. Un invité ne peut plus couper les sauvegardes de l'hôte : `Cable::accept` jette tout état
  reçu par l'hôte et tout état après le premier chez l'invité ; un hôte dont le cœur n'est plus de
  confiance n'a jamais la ligne « safe » (`link_save::Game::Unknown`).
- [x] F2. Bornes dans `Cable::accept` : état plafonné à `MAX_STATE_BYTES` (16 Mio, au-delà abandonné
  et plus rien accumulé), masques refusés au-delà de `frame + MASK_WINDOW` (600 images).
- [x] F3. `save_job` et `save_state` revérifient `resume_trusted()` après avoir pris l'état.
- [x] F4. « safe » jamais dit à l'invité si l'écriture de début a été refusée, ni à personne tant
  qu'une sauvegarde attend encore la carte.
- [x] F5. Le début du lien écrit aussi l'état de reprise et remet les deux échéances.
- [x] F6. `trusted_sav` ne demande plus rien au cœur, et ne journalise plus, quand le snapshot n'est
  déjà pas fiable.
- [x] F7. Vidage de la bande à `EndLink` retiré : rien n'est enregistré tant qu'un transport existe,
  la bande vidée au début est donc encore vide à la fin. Le test ne garde que ce qui est prouvé
  (vide pendant le lien, se remplit de nouveau après).

Décisions du round 1 :

- 2026-12-22 écritures de début et de fin de lien restent synchrones — le toast doit dire vrai au
  moment où il s'affiche — si faux : un à-coup à la fin du lien sur carte lente, à mesurer sur console.
- 2026-12-22 fins par capot, alimentation, extinction inchangées — elles écrivent déjà par
  `flush_resume` — si faux : rien de perdu, seulement pas de ligne « safe » sur ces fins.
- 2026-12-22 « safe » refusé dès qu'une sauvegarde quelconque attend la carte (pas seulement celle du
  jeu lié) — plus simple et plus prudent — si faux : une ligne en moins.

## Round 2 (relectures sur 6f53e6b4 : code PASS, sécurité PASS, deux mineurs et une preuve)

- [x] G1. « safe » par comparaison avec le début de session réservé à l'invité d'un lien CÂBLE
  (`link_player` posé et non nul). Un invité de lien par paquets garde son jeu : cœur non fiable =
  jamais « safe ». Accès de test `App::set_link_player`.
- [x] G2. Aide de test `NoWrites` sous Unix : si le dossier accepte encore une écriture (root), le
  test se saute avec un message au lieu d'échouer.
- [x] G3. Preuve : avec `cable.rs` de 07a96ad9, le test de l'hôte qui reçoit un état échoue sur
  « the host tried to load what its joiner sent » (`unserialize` appelé, donc `same_bios` passé).

## Intégration de ffd316db (PR 50 à 60)

- [x] Conflits : `toast.rs` et son test (60 messages fixes : 54 + 1 de la PR 50 + 5 du lot).
- [x] Interaction avec la PR 56 : la fenêtre « chargement tout juste fait » se ferme au début d'un lien,
  sinon un chargement juste après le lien ne gardait pas ce que le lien avait laissé. Test
  `before_load::a_load_right_after_a_link_keeps_what_the_link_left`, rouge avant.
- `Backups/link` reste hors de la purge des copies de synchro (PR 53) : rien n'y est jamais effacé.
- `app::the_game_does_not_draw_during_the_insert` : instable déjà sur d35752aa (5 échecs sur 25, branche
  4 sur 25, en alternance machine au repos), traité par la PR 60.
- [x] Cœur muet au début du lien (2 s sans réponse) : l'invité n'est plus jamais dit « intact ». Test
  `link_save::a_joiner_whose_core_gave_no_save_as_the_link_began_is_not_told_it_is_safe`, rouge avant.
