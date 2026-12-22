# États datés — l'instant d'avant chargement gardé sur la carte (proposition 25)

Base : console-build bdc48d53. Branche : claude/etats-dates-2def. Cadrage : brief orchestrateur (task_eb27ffccecce), plan déjà validé.

## État des lieux (bdc48d53)
- Pas d'emplacements numérotés. Chaque jeu a un anneau de 10 états dans `States/<console>/<cœur>/<jeu>/`, nommés par leur date (`2026-08-09_14-32-05.state` + `.png`) : `crates/slot-store/src/ring.rs`. Une sauvegarde n'écrase donc jamais un état ; la 11e fait tomber le plus ancien.
- Écritures déjà atomiques (`atomic_write` : fichier temporaire, fsync, renommage, syncfs) : vignette puis état, puis éviction.
- Reprise automatique : `resume.state`, à part de l'anneau, avec `resume-before.state` (reprise mise de côté) et `resume-refused-<date>.state`. Jamais montrée dans l'album.
- Dates : l'album des états (ligne « États » du menu en jeu, ou double appui) titre déjà l'état choisi par son âge : « à l'instant », « il y a N min », « il y a N h » jusqu'à 12 h, puis date et heure (`Polaroids::relative_time`, traduit en français).
- Ce qui se perd sans retour :
  1. Charger un état : l'instant d'avant n'est gardé qu'en mémoire, 30 s (`PendingUndo::Load`, touche X ou « Annuler chargement »). Passé ce délai, à l'éjection ou à la coupure, il est perdu. C'EST LE TROU.
  2. La 11e sauvegarde : le plus ancien des 10 tombe ; rattrapable 30 s (« Annuler sauvegarde »).
  3. Réinitialiser le jeu : pareil, 30 s en mémoire. Hors périmètre.
- PSP : le cœur PSP de slot passe par le même anneau. PPSSPP autonome garde ses propres états (.ppst) et son menu ; seul l'état réservé `floppy-resume.ppst` vient de Floppy (lot psp-pause-auto-state). Hors périmètre ici.
- Accès web (`server/states.rs`) : ne liste que les états datés et la reprise.

## Tâches
- [x] État des lieux
- [x] Tests rouges slot-store, slot, slot-ui (sans le code du lot : 9/11 rouges côté slot, 1 côté slot-ui ; art-work/etats-dates/mesures.txt)
- [x] Fond : `StateRing::keep_before_load / before_load / remove_before_load` (crates/slot-store/src/before_load.rs), appelé par `App::load_file`
- [x] Devant : l'album montre « Avant chargement » comme un état de plus (titre seul, aucun écran ni réglage)
- [x] Traduction (locales/fr.po → i18n_fr.rs, floppy.pot)
- [x] Rendus avant/après (640, 720, normal, pixel, fr ; en 640) + mesures.txt
- [x] Review r1 : reviewer FAIL (M1 2e chargement dans la foulée, M2 date du nouveau, m1 à m3), sécurité PASS (3 mineurs), design FAIL (titre réduit) → tous corrigés (3c134233)
- [x] Review r2 : design PASS ; reviewer FAIL (P1 majeur : sauvegarde ou reset entre deux chargements rouvrait M1 ; P2 mineur : existant daté 9999) → corrigés avec tests, NON relus (2 rounds atteints, remonté à l'orchestrateur)
- [x] Vérifs complètes sur 93a109cc : slot-store exit 0, slot-ui exit 0 ; slot : seuls les rouges connus de Windows (app, bootlogo, emu, header_index_boot, in_game_menu, in_game_menu_session, romm_conf, server_files, wifi_sp) + shot_loader instable, vert rejoué seul ; clippy local rouge sur slot-gfx/fbdev.rs (non touché, code mort sous Windows), vert en CI
- [x] PR 56 vers console-build, CI verte
- [x] Tour 3 (relecture Opus de 93a109cc par l'orchestrateur, FAIL 1 majeur) : base a53ef465 intégrée par merge ; annulation qui ne rend pas l'instant gardé, fenêtre glissante, alarme vérifiée, ancien impossible à retirer — tests rouges puis verts

## Décisions
- 2026-12-22 « écrire sur un emplacement occupé garde l'ancien contenu une fois » : sans objet tel quel, Floppy n'a pas d'emplacements, une sauvegarde n'écrase rien. Le seul équivalent est l'éviction du plus ancien des 10, déjà rattrapable 30 s. Non étendu — coût si faux : le 11e état sauvegardé fait perdre le plus ancien après 30 s.
- 2026-12-22 fichiers `before-load_<date>.state/.png` dans le dossier de l'anneau : le nom porte la date (pas de 3e fichier, pas de mtime FAT), le nouveau est écrit en entier avant que l'ancien soit retiré ; à la lecture le plus récent gagne. Hors anneau (`is_stamp` le refuse) : ne compte pas dans les 10, pas servi par l'accès web. Coût si faux : un nom de plus à connaître pour les outils qui lisent le dossier.
- 2026-12-22 recharger « Avant chargement » garde à son tour l'instant courant : une erreur dans l'autre sens se rattrape aussi.
- 2026-12-22 le raccourci « charger » (dernier état) ignore « Avant chargement » : il charge toujours la dernière sauvegarde voulue par le joueur.
- 2026-12-22 âges : libellés existants gardés tels quels (pas de « hier » ajouté : la date suit après 12 h).
- 2026-12-22 « Protéger un état » : non retenu (brief).
- 2026-12-22 r1 M1, revu au tour 3 (décision de l'orchestrateur) : un chargement fait dans les 30 s qui suivent l'écriture d'un « avant chargement » ne le remplace pas, et il rouvre la fenêtre pour 30 s (elle glisse) : essayer plusieurs états à la suite garde le tout premier instant. Seule l'annulation du chargement qui a écrit l'instant gardé referme la fenêtre (on y est revenu) ; l'annulation d'un reset ou d'un chargement suivant ne la referme pas ; l'éjection la referme. Coût si faux : après un chargement voulu, tout ce qui est joué tant que les chargements s'enchaînent à moins de 30 s n'est gardé qu'en mémoire (annulation), comme sur la base ; l'instant gardé peut alors dater de plusieurs minutes.
- 2026-12-22 limite connue : la fenêtre ne vit qu'en mémoire ; après un redémarrage, le premier chargement remplace l'instant gardé.
- 2026-12-22 r1 design : titre « Avant chargement » seul, sans âge — avec l'âge le texte était réduit sous la taille des autres titres. Écart au brief (« chaque état montre son âge ») : les sauvegardes gardent leur âge, cette vignette unique non. Coût si faux : le joueur ne voit pas de quand date l'instant gardé.
- 2026-12-22 r1 m2 : la vignette est rangée par date, donc en tête de l'album juste après un chargement ; « ouvrir l'album + A » la recharge alors au lieu de la dernière sauvegarde. Sans perte (l'instant courant est gardé à son tour hors fenêtre). Laissé.
- 2026-12-22 non prouvé : coût d'une écriture de plus à chaque chargement sur gros états (PSP, NDS) — même coût qu'une sauvegarde ; à mesurer sur console.
- 2026-12-22 non prouvé : `load_file` garde l'instant même quand `resume_trusted()` est faux (là où `save_state` refuse) ; aucun scénario de perte trouvé.
