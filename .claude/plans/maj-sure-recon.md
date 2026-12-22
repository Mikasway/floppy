# Recon : mise à jour de l'application et démarrage
Commit: 4b39ef5a3018f16e07a030859de75f357d68b4a6 (console-build)    Date: 2026-12-22

Méthode : lecture seule, rien compilé, aucun test lancé, console non touchée. Six scouts, puis un scout frais sur 21 affirmations porteuses (18 confirmées, 3 précisées ici, 0 infirmée). « Déduit » = inférence, non lu tel quel.
Sources externes, citées hors du contrôle automatique des ancres :
- **BaseOS** : dépôt public pvaibhav/BaseOS, tag v1.5.5 = 597c3216 (version donnée comme vérifiée par `README.md:218`), comparé à v1.7.0 = c73b395f.
- **ZyperOS** c9e405e9 et **Pocket UI** eca5dbdd, sous art-work/outsiders/.

## Questions
1. (comment marche) Parcours complet d'une mise à jour
2. (où vit) Ce qui reste de la version précédente
3. (comment marche) Nouvelle version qui ne démarre pas
4. (où vit) Frontière Floppy / BaseOS / chargeur
5. (où vit) Moments observables après le démarrage
6. (où vit) Différences entre consoles
7. (comment testé) Tests existants

## 1. Parcours d'une mise à jour
**Découverte**
- L'application vient de la dernière release GitHub de Mikasway/floppy, via `versions.json` ; BaseOS vient de slot-cfw.fyi : `crates/slot/src/update.rs:339-347`.
- Offre seulement si la version est strictement supérieure : `crates/slot/src/update.rs:180-185`. Une version inférieure n'est donc jamais proposée.
- Recherche à la demande (`crates/slot/src/app.rs:14605`) ou automatique, sur l'étagère et Wi-Fi déjà actif (`crates/slot/src/app.rs:14677-14694`). L'installation demande un appui : `crates/slot/src/app.rs:14629-14633`.

**Téléchargement et contrôles**
- Le zip est chargé entier en mémoire, plafond 160 Mio : `crates/slot/src/update.rs:811`.
- Taille exacte puis SHA-256 : `crates/slot/src/update.rs:440-446`. Le hachage vient du `versions.json` de la même release : `crates/slot/src/update.rs:136`.
- Cinq fichiers exigés (slot, launch_frontend.sh, mgba, gpsp, gambatte) : `crates/slot/src/update.rs:12-18`, contrôlés en `crates/slot/src/update.rs:223-225`.
- L'espace libre n'est mesuré que pour BaseOS : `crates/slot/src/update.rs:738-742`.
- Cherché, pas trouvé : signature, contrôle d'architecture du binaire, essai d'exécution avant bascule.

**Pose**
- Destination : `System.new/` à la racine de la carte. Elle est vidée avant, et supprimée en cas d'erreur : `crates/slot/src/update.rs:195-203`.
- Chaque fichier est écrit sans fsync ; `.manifest` passe en dernier et sert de marqueur « complet » : `crates/slot/src/update.rs:205-229`.
- Pour le manifeste : fsync du fichier temporaire, renommage, puis fsync du dossier et `syncfs` : `crates/slot-store/src/atomic.rs:8-39`. Le `syncfs` passe donc **après** le renommage, et ses erreurs sont ignorées. Déduit : une coupure entre les deux peut laisser un manifeste présent et des fichiers incomplets. Le script ne revérifie aucun contenu.

**Application**
- slot sort sans redémarrer la console : `crates/slot/src/device_app.rs:158-161`. BaseOS relance le script (§3).
- C'est le script **déjà installé** (l'ancienne version) qui applique, dans `apply_update` : `card/System/launch_frontend.sh:49-77`. Il passe avant les démons, le logo et slot, mais après la rotation des journaux : `card/System/launch_frontend.sh:16-23`.
- Ordre : `mv -f` de chaque fichier ; slot puis launch_frontend.sh en dernier ; `sync` ; suppression de **tout fichier de `System/` absent du manifeste** ; suppression de `System.new` ; `sync` ; `exec` du nouveau script.
- Seul `System/` est écrasé : seules ces entrées du zip sont extraites, `crates/slot/src/update.rs:239-245`.

**Fabrication** : `tools/make-release.sh:77-123` assemble une base, `card/System` et le binaire, puis écrit `versions.json`. La publication contrôle la présence des fichiers et la cohérence des noms : `.github/workflows/publish-release.yml:24-41`.

**BaseOS (autre circuit)** : un `.bosupd` posé sur la carte après contrôle d'espace, taille et SHA-256 (`crates/slot/src/update.rs:563-608`), puis redémarrage. BaseOS l'applique.

## 2. Ce qui reste de la version précédente
- **Aucune copie.** `mv -f` écrase fichier par fichier : `card/System/launch_frontend.sh:46`. Les fichiers obsolètes sont supprimés : `card/System/launch_frontend.sh:68-72`.
- **Marqueur** : `System.new/.manifest`, pendant la seule préparation. Aucun marqueur « à valider » après application.
- **Journal** : « applying update » / « update applied » dans `Logs/slot-session.log`, sans numéro de version : `card/System/launch_frontend.sh:56`, `card/System/launch_frontend.sh:74`.
- `Logs/slot.log` ne garde qu'une génération : `card/System/launch_frontend.sh:130`. Déduit : deux relances suffisent à perdre le journal du premier échec.

## 3. Si la nouvelle version ne démarre pas
**Qui relance** (lu dans BaseOS v1.5.5)
- BusyBox init relance `frontend-session` sans fin : overlay/etc/inittab ligne 4 (`::respawn:`).
- `frontend-session` choisit le premier présent : `System/frontend` (binaire), `System/launch_frontend.sh`, puis `System/slot` : overlay/usr/sbin/frontend-session lignes 164-174. Il s'efface par `exec`, lignes 233-242.
- Il ne lit aucun code de sortie, ne compte rien et n'essaie pas l'entrée suivante après un échec (docs/01-rootfs-and-init.md, §4, l'affirme aussi).
- Côté Floppy, la dernière ligne est un `exec` de slot, sans boucle ni compteur : `card/System/launch_frontend.sh:133`.

| Cas | Effet |
|---|---|
| Binaire qui plante ou bibliothèque manquante | slot sort, init relance le script, même binaire relancé : boucle sans limite trouvée (déduit de l'enchaînement lu) |
| Écran qui ne s'ouvre pas | message puis `return`, code 0 : `crates/slot/src/device_app.rs:37-51` ; même boucle |
| Écran noir, slot vivant | rien ne le tue ni ne le relance |
| Boucle principale figée | piles vidées dans le journal après 4 s, sans tuer ni relancer : `crates/slot/src/watchdog.rs:64-114` |
| Blocage avant la boucle | non couvert : le chien de garde démarre juste avant elle, `crates/slot/src/device_app.rs:139-142` |
| Coupure pendant la préparation | pas de manifeste : `System.new` jeté, `card/System/launch_frontend.sh:51-55` |
| Coupure pendant les `mv` | reprise au lancement suivant, les fichiers déjà déplacés sont sautés : `card/System/launch_frontend.sh:44-47` |
| `mv` en échec | « UPDATE FAILED », `System.new` gardé, puis slot lancé sur un `System/` mélangé : `card/System/launch_frontend.sh:58-66` ; nouvel essai au lancement suivant |
| `launch_frontend.sh` absent, slot présent | BaseOS lance slot directement (même sélection) : pas de `apply_update`, ni démons, ni journal sur la carte |
| `launch_frontend.sh` présent mais abîmé | relancé en boucle, sans passer à `System/slot` |

- Chargement d'un jeu : un filet existe déjà. La marque `slot-loading`, dans `SLOT_RUN`, ramène à l'étagère si slot est tombé pendant le chargement : `crates/slot/src/app.rs:1518-1612`. Elle ne couvre pas un plantage du menu et disparaît au redémarrage (`/run` est un tmpfs, BaseOS overlay/etc/init.d/rcS ligne 74).
- Signal fatal : une ligne dans le journal (`crates/slot/src/crash.rs:72-86`), puis `card/System/coresave.sh:12-28` garde une trace dans `Logs/crash/`. Rien n'est relancé par ce script.

**Essai et retour de BaseOS, pour lui seul** : `baseos-update boot-check` compte les démarrages et revient à l'autre partition au troisième non confirmé. La confirmation tombe **dès que `frontend-session` démarre**, avant le lancement de Floppy (frontend-session lignes 41-48 ; docs/07-partition-layout-and-updates.md, §5). Un Floppy qui plante ne déclenche donc pas ce retour.

**Références**

| | ZyperOS | Pocket UI |
|---|---|---|
| Copie | dossier `.prev` (zyperos-src/update/apply.sh, lignes 156-180) | lien `previous`, versions côte à côte (docs/UPDATES.md) |
| Sain quand | 10 s d'écrans qui tournent (zyperos-src/src/shelf_draw.c, lignes 136-153) | première image (pocket-ui-src/src/update.rs, lignes 1085-1100), puis 120 s pour `known-good` |
| Raté quand | 3e démarrage sans confirmation (zyperos-src/update/apply.sh, lignes 197-213) | sortie avant confirmation, ou 45 s sans image (deploy/run-pocket-ui.sh, lignes 590-650) |
| Porteur | script dans l'image système | lanceur parent qui reste vivant |
| Mode secours | aucun trouvé | `--safe`, puis EmulationStation (deploy/run-pocket-ui.sh, lignes 804-815) |

## 4. Frontière
**Dans le dépôt Floppy** (tout `/mnt/sdcard/System/`)
- `launch_frontend.sh`, `led.sh`, `lid.sh`, `coresave.sh`, `repair.sh`, `slotlink.sh`, `external/`, `dev/ssh.sh`, copiés de `card/System/` : `tools/make-release.sh:77-78`.
- Le binaire `slot`.
- Les cœurs sont dans le zip mais repris d'une base (slot officiel, release précédente) : `tools/make-release.sh:52-72`.

**BaseOS** : `/init`, `inittab`, `rcS`, `frontend-session`, `baseos-update`, `baseos-splash`, le chargeur dynamique `ld-linux`, le montage de la carte (rcS lignes 321-335 : `fsck.fat` n'est lancé que si le premier montage échoue).
**Chargeur et noyau** : hors du dépôt Floppy.

**Point de passage exact** : `exec /bin/sh /mnt/sdcard/System/launch_frontend.sh`, frontend-session ligne 240.
- Fourni par BaseOS : carte montée, répertoire courant sur la carte, variables de `/etc/baseos-release` exportées, sortie vers `/tmp/generic.log`.
- Rendu par Floppy : seulement la fin du processus. Le code de sortie est ignoré par init.
- v1.7.0 : même sélection et même `exec`, dans rootfs/overlay/usr/sbin/frontend-session. Nouveauté : pas de relance pendant un arrêt en cours. L'inittab appelle maintenant `baseos-init frontend`, dont la source n'a pas été lue.

**Persistance** : `/data` est une partition ext4 de BaseOS (rcS ligne 120, repli tmpfs si le montage échoue). Floppy y écrit déjà le résultat de réparation : `card/System/repair.sh:22-23`.

## 5. Moments observables
Dans l'ordre du démarrage :

| Moment | Code | Trace existante |
|---|---|---|
| Écran ouvert | `crates/slot/src/device_app.rs:32-52` | ligne `slot: boot:` dans le journal |
| Bibliothèque lue | `crates/slot/src/app.rs:1438-1444` | idem ; erreur seulement journalisée, étagère vide si la carte est illisible |
| Manettes ouvertes | `crates/slot/src/device_app.rs:97` | un échec est journalisé, la boucle continue sans manette |
| Entrée en boucle | `crates/slot/src/device_app.rs:139-142` | démarrage du chien de garde |
| **Première image** | `crates/slot/src/device_app.rs:252-256` | `/run/boot-first-frame` et `/run/boot-trace` : `crates/slot-power/src/device.rs:52-80` |
| Première entrée reçue | — | aucune trace |

- La « première image » est posée après le premier `swap` réussi. Ce n'est pas la preuve qu'un œil la voit, ni que les visuels du menu sont chargés.
- `/run/boot-first-frame` n'est écrit qu'une fois par allumage ; les relances ajoutent `first-frame-again` à `/run/boot-trace`. Aucun lecteur trouvé dans Floppy hors test, ni dans les scripts et docs de BaseOS v1.5.5.
- Reprise directe dans un jeu : le cœur commence à s'ouvrir avant la première image du menu (`crates/slot/src/session.rs:76-81`). La première image n'implique donc pas que le jeu tourne ; c'est un autre signal, `crates/slot/src/session.rs:452-456`.
- Aucun écran « carte absente » dans slot. BaseOS affiche « INSERT SD CARD » avant de lancer Floppy (frontend-session lignes 96-114).

## 6. Consoles
| | H700 (RG34XX-SP, RG35XX-H, RG35XX-SP…) | RG DS+ |
|---|---|---|
| Paquet publié | un seul zip `-h700` | aucun : arbre local seulement, `taskfile.yml:621-675` |
| Mise à jour de l'application | oui | **jamais proposée** : `crates/slot/src/update.rs:115-118` |
| Script de lancement | commun | le même fichier, sans branche par modèle : `taskfile.yml:632` |
| Écran | framebuffer | KMS, deux écrans : `crates/slot/src/device_app.rs:32-36` |
| CI | lints ; construction sur tag | lints : `.github/workflows/lint.yml:43-45` |

- Toute cible autre que `rgdsplus` compte comme H700 : `crates/slot/src/update.rs:58-69`.
- Vérification annoncée sur la seule RG34XX SP, BaseOS 1.5.5 : `README.md:218`.
- Le comportement de relance décrit en §3 est lu dans BaseOS **H700**. `rgdsplus` est absent de `devices.json` en v1.5.5 comme en v1.7.0 : la relance sur RG DS+ n'est pas établie.
- `release.yml` (tags `v*`) publie un zip nommé autrement, sans `versions.json` : `.github/workflows/release.yml:81-83`. Déduit : la console n'y trouverait pas de mise à jour.

## 7. Tests
**Aucun workflow ne lance de test** ; la CI fait des lints : `.github/workflows/lint.yml:36-45`. Les tests se lancent à la main par `task test` et `task test:card` : `taskfile.yml:46-56`, `taskfile.yml:143-152`.

| Fichier | Couvre |
|---|---|
| `card/test-launch.sh:129-190` | application, manifeste absent, reprise à moitié (état simulé), présence du script pendant l'échange, échec du `mv` de slot |
| `crates/slot/tests/update.rs:230-415` | préparation, manifeste, chemins piégés, taille et hachage faux |
| `crates/slot/tests/update_ui.rs:143-1039` | états d'écran, annulation, batterie, avec un faux moteur |
| `crates/slot-power/tests/first_frame.rs:8-52` | écriture du marqueur de première image |

**Non couvert**
- slot qui échoue au lancement : le faux chargeur réussit toujours, `card/test-launch.sh:46-47`.
- Échec du `mv` d'un autre fichier que slot ; interruption pendant la suppression des obsolètes : `card/System/launch_frontend.sh:62-73`.
- Assemblage réel réseau et installation : `crates/slot/src/update.rs:679-762`.
- Refus du RG DS+ et disque plein pendant l'extraction : `crates/slot/src/update.rs:115-118`, `crates/slot/src/update.rs:205-222`.
- Sortie pour relance et première image dans la boucle : `crates/slot/src/device_app.rs:158-161`, `crates/slot/src/device_app.rs:252-256`.

## Contraintes
**Faisable dans le seul dépôt Floppy** (au sens : le code concerné lui appartient)

| Quoi | Preuve |
|---|---|
| Agir avant, pendant et après l'échange des fichiers | `apply_update` est dans le dépôt : `card/System/launch_frontend.sh:49-79` |
| Exécuter du code à chaque relance, donc constater un essai non confirmé | init relance `frontend-session`, qui relance ce script (BaseOS, inittab ligne 4 ; frontend-session ligne 240) |
| Garder un état d'un allumage à l'autre | carte, ou `/data`, déjà utilisé : `card/System/repair.sh:22-23` |
| Garder un état entre relances du même allumage | `/run`, déjà utilisé : `card/System/launch_frontend.sh:4` |
| Écrire depuis slot à la première image | point existant : `crates/slot/src/device_app.rs:252-256` |
| Afficher un message sans slot | `baseos-splash`, déjà appelé : `card/System/launch_frontend.sh:40` |

**Limites de fait, dans ce même périmètre**
- La mise à jour qui apporte un nouvel `apply_update` est elle-même appliquée par **l'ancien** script : `card/System/launch_frontend.sh:49-76`.
- Tout fichier rangé dans `System/` hors manifeste est supprimé à la mise à jour suivante : `card/System/launch_frontend.sh:68-70`.
- Le script disparaît à l'`exec` : aucun processus parent Floppy ne surveille slot, `card/System/launch_frontend.sh:133`. Un slot figé ne rend pas la main, donc ne provoque aucune relance.
- `led.sh` et `lid.sh` restent vivants en arrière-plan à côté de slot : `card/System/launch_frontend.sh:81-92`.
- La carte est en FAT ou exFAT (montage BaseOS, rcS lignes 324-325).

**Pas faisable sans toucher BaseOS, le chargeur ou la CI**

| Quoi | Preuve |
|---|---|
| Rattraper un `launch_frontend.sh` abîmé | BaseOS le choisit s'il existe et n'essaie pas la suite (frontend-session lignes 164-174 et 240) |
| Changer la politique de relance d'init | inittab ligne 4, dans l'image BaseOS |
| Lier le retour arrière de BaseOS à la santé de Floppy | confirmation avant le lancement de Floppy (frontend-session lignes 41-48) |
| Agir si la carte ne se monte pas, ou si noyau ou système ne démarrent pas | Floppy est entièrement sur la carte, lancé après |
| Faire tourner les tests existants automatiquement | aucun workflow ne le fait : `.github/workflows/lint.yml:36-45` |

## Questions ouvertes
- Délai entre deux relances par BusyBox init : non lu.
- Version de BaseOS réellement installée sur la console du propriétaire : non vérifiée (console interdite).
- Relance et système du RG DS+ : source non trouvée dans pvaibhav/BaseOS.
- `mv -f` sur FAT/exFAT pendant une coupure réelle : aucun essai trouvé ; seul un état simulé est testé.
- Espace libre et taille d'une seconde copie de `System/` sur la carte : non mesurés.
- État actuel des tests (verts ou non) : non lancé.
