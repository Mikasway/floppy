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
- [ ] Tests rouges slot-store : l'instant d'avant est gardé, un seul, remplacé ; écriture coupée → l'ancien reste lisible ; il n'entre pas dans l'anneau des 10
- [ ] Tests rouges slot : charger par erreur → l'instant d'avant est sur la carte et se recharge, même après 30 s et après éjection ; il apparaît dans l'album ; Y l'efface
- [ ] Tests rouges slot-ui : titre « Before Load · <âge> », français sans débordement
- [ ] Fond : `StateRing::keep_before_load / before_load / remove_before_load`, appelé par `App::load_file`
- [ ] Devant : l'album montre « Avant chargement » comme un état de plus (titre seul, aucun écran ni réglage)
- [ ] Traduction (locales/fr.po → i18n_fr.rs, floppy.pot)
- [ ] Rendus avant/après (640, 720, normal, pixel, fr ; en 640) + mesures.txt
- [ ] Vérifs : slot-store, slot-ui complet, tests slot touchés, puis suite complète une fois
- [ ] Review r1 (reviewer fable, security opus, design fable)
- [ ] PR vers console-build, CI verte

## Décisions
- 2026-12-22 « écrire sur un emplacement occupé garde l'ancien contenu une fois » : sans objet tel quel, Floppy n'a pas d'emplacements, une sauvegarde n'écrase rien. Le seul équivalent est l'éviction du plus ancien des 10, déjà rattrapable 30 s. Non étendu — coût si faux : le 11e état sauvegardé fait perdre le plus ancien après 30 s.
- 2026-12-22 fichiers `before-load_<date>.state/.png` dans le dossier de l'anneau : le nom porte la date (pas de 3e fichier, pas de mtime FAT), le nouveau est écrit en entier avant que l'ancien soit retiré ; à la lecture le plus récent gagne. Hors anneau (`is_stamp` le refuse) : ne compte pas dans les 10, pas servi par l'accès web. Coût si faux : un nom de plus à connaître pour les outils qui lisent le dossier.
- 2026-12-22 recharger « Avant chargement » garde à son tour l'instant courant : une erreur dans l'autre sens se rattrape aussi.
- 2026-12-22 le raccourci « charger » (dernier état) ignore « Avant chargement » : il charge toujours la dernière sauvegarde voulue par le joueur.
- 2026-12-22 âges : libellés existants gardés tels quels (pas de « hier » ajouté : la date suit après 12 h).
- 2026-12-22 « Protéger un état » : non retenu (brief).
