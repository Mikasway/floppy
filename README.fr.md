<p align="center"><img src=".github/resources/floppy-logo.png" alt="Logo officiel de Floppy, une disquette au-dessus du mot Floppy" width="228"></p>

<h1 align="center">Floppy</h1>

<p align="center"><a href="README.md">English</a></p>

<p align="center">
<b>Tes cartouches sur une étagère. Tes sauvegardes d’une console à l’autre.</b><br>
Une interface de rétrogaming pour l’Anbernic RG34XX SP, sous BaseOS.
</p>

<p align="center">
<img src="https://img.shields.io/badge/Anbernic-RG34XX%20SP-555?style=for-the-badge" alt="Console : Anbernic RG34XX SP">
<a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--3.0-c0392b?style=for-the-badge" alt="GPL-3.0"></a>
</p>

<p align="center">
<a href="https://github.com/Mikasway/floppy/releases/download/v3.0.4/floppy-v3.0.4-h700.zip"><b>⬇ Télécharger Floppy 3.0.4</b></a> ·
<a href="#installation"><b>Installer</b></a> ·
<a href="#nouveautés"><b>Nouveautés</b></a> ·
<a href="#-nouveau--la-synchro-entre-consoles"><b>Synchro</b></a> ·
<a href="#consoles"><b>Consoles</b></a> ·
<a href="#sources-et-crédits"><b>Crédits</b></a>
</p>

<p align="center"><img src=".github/resources/floppy-hero.png" alt="Cartouches, disques et UMD sur l’étagère de Floppy" width="100%"></p>

Dans Floppy, chaque jeu est une **cartouche sur une étagère** : on la choisit, on l'insère, on
joue. **Game Boy, Game Boy Color, GBA, NES, Super Nintendo, Mega Drive, Master System, Game Gear,
PlayStation et PSP** ont chacune leur cartouche, leur disque ou leur UMD. Sur le même Wi-Fi, tu peux
reprendre une partie sur une autre console avec ta sauvegarde.

> **Merci à [@RetroGameCorps](https://www.youtube.com/@RetroGameCorps) et
> [@TechDweeb](https://www.youtube.com/@TechDweeb).** Vos vidéos m’ont donné envie de me lancer
> dans le rétrogaming. Floppy porte un clin d’œil à chacun de vous avec deux fonds en pixel art,
> le tapis de découpe vert de Retro Game Corps et le bureau en bois de TechDweeb.
>
> *If you ever give Floppy a try on one of your handhelds, I’d love to hear what you think.*

Merci à [slot.](https://github.com/slot-cfw/slot) pour l'idée de départ : on a créé Floppy à partir
de là, avec toutes les nouveautés ci-dessous.

## Installation

Floppy est l’interface : l’étagère, les menus et les émulateurs. Il tourne sur **BaseOS**, un petit
système qui prend la place de celui d’Anbernic sur la carte. On installe donc BaseOS, puis
Floppy.

**Ce qui est vérifié** : Floppy 3.0.4 sur RG34XX SP, avec BaseOS 1.5.5. C’est la seule console prise en
charge aujourd’hui. Les autres consoles H700 et les autres formats d’écran sont prévus, pas encore
disponibles.

### Avant de commencer

- Une Anbernic RG34XX SP.
- Une carte microSD d’au moins 4 Go pour BaseOS, avec de la place en plus pour tes jeux. Une seule
  suffit.
- Un ordinateur et un lecteur de carte microSD.
- Au moins deux jeux à toi. Floppy n’en fournit aucun.

La console a deux fentes. **TF1** (aussi appelée SD1) reçoit la carte de BaseOS. **TF2** (SD2) peut
recevoir une seconde carte, pour Floppy et tes jeux. Avec une seule carte, tout va sur TF1 et TF2 reste
vide.

⚠️ Installer BaseOS **efface toute la carte**. Si c’est celle d’origine, copie d’abord son contenu sur
ton ordinateur, ou prends une autre carte.

### 1. Installer BaseOS

BaseOS est déjà sur ta console ? Passe directement à l’étape 2 : tu n’as rien à effacer.

Le [guide officiel de BaseOS](https://github.com/pvaibhav/BaseOS/wiki/BaseOS-Install-Guide) (en anglais)
montre chaque étape et donne l’outil pour écrire la carte. En bref :

1. Télécharge [BaseOS](https://github.com/pvaibhav/BaseOS/releases/latest) : le fichier de la RG34XX SP
   commence par `baseos-rg34xxsp` et finit par `.img.zip`. Décompresse-le. Ce lien donne la dernière
   version, plus récente que celle vérifiée : en cas de souci, prends la
   [1.5.5](https://github.com/pvaibhav/BaseOS/releases/tag/v1.5.5).
2. Écris le fichier `.img` sur la carte avec l’outil du guide. Copier le fichier ne suffit pas. Attends la
   fin de la vérification, puis éjecte la carte proprement.
3. Mets la carte dans TF1 et allume la console. BaseOS agrandit son espace, puis affiche
   **ADD FRONTEND TO SD CARD**. C’est normal : il attend Floppy.
4. Maintiens POWER pour éteindre.

### 2. Installer Floppy

1. Télécharge [Floppy 3.0.4](https://github.com/Mikasway/floppy/releases/download/v3.0.4/floppy-v3.0.4-h700.zip)
   et décompresse-le.
2. Remets la carte dans l’ordinateur et ouvre le volume `BASEOS`. Ne le formate pas. Avec deux cartes,
   ouvre plutôt la seconde, formatée en FAT32 ou en exFAT, avec une table de partition MBR. Formater
   une carte efface tout ce qu’elle contient.
3. Copie **ce qu’il y a dans** le dossier `floppy-v3.0.4`, pas le dossier lui-même. Les dossiers
   `System`, `Games` et `BIOS` doivent se voir dès que tu ouvres la carte.

### 3. Ajouter tes jeux et les BIOS

Pose chaque jeu dans le dossier de sa console :

| Console | Dossier |
|---|---|
| Game Boy, Game Boy Color, GBA | `Games/GB`, `Games/GBC`, `Games/GBA` |
| NES, Super Nintendo | `Games/NES`, `Games/SNES` |
| Mega Drive, Master System, Game Gear | `Games/MD`, `Games/SMS`, `Games/GG` |
| PlayStation, PSP | `Games/PS1`, `Games/PSP` |

**Mets au moins deux jeux.** Avec un seul, Floppy le lance dès l’allumage et ne montre pas l’étagère :
tu n’aurais accès ni au Wi-Fi ni aux Réglages.

Mets les jeux directement dans ces dossiers et décompresse-les : Floppy 3.0.4 ne lit ni les `.zip` ni les
`.7z`, et ne cherche pas dans les sous-dossiers. Formats acceptés : `.gb` et `.gbc` pour Game Boy et Game
Boy Color, `.gba` pour GBA. Pour les autres consoles, vois `LISEZMOI.txt`, à la racine de la carte.

Un BIOS est un fichier de la console d’origine. Floppy n’en fournit pas. Ils vont dans `BIOS/` :

- **PlayStation** : conseillé, `scph5501.bin`, `scph1001.bin` ou `scph7001.bin`.
- **PSP** : rien à ajouter.
- **Neo Geo** : pas dans la 3.0.4. Voir [Consoles](#consoles) pour la branche `main`.
- **Les autres** : pas besoin de BIOS, sauf pour les jeux NES en `.fds`, qui demandent `disksys.rom`.

### 4. Premier démarrage

1. Éjecte la carte depuis l’ordinateur. Avec une seule carte, remets-la dans TF1. Avec deux, BaseOS va
   dans TF1 et Floppy dans TF2. Allume : Floppy demande la langue, puis l’heure.
2. L’étagère s’affiche. **Gauche / Droite** choisissent un jeu, **L1 / R1** changent de console et **A**
   lance le jeu.
3. En jeu, **MENU** ouvre le menu. Maintenu, il ramène à l’étagère. Sur PSP, **MENU** ouvre le menu de
   PPSSPP, dont le dernier bouton, *Quitter*, ramène à l’étagère.
4. Sur l’étagère, **MENU** ouvre les Réglages. Connecte la console dans *Système > Wi-Fi*, puis lance
   *Outils > Récupérer les images* pour habiller tes cartouches.

### Mettre à jour

*Réglages > Système > Mises à jour* cherche une nouvelle version de Floppy ou de BaseOS. Avec le Wi-Fi,
sur l’étagère, la console regarde aussi toute seule, peu après le démarrage puis toutes les 6 heures.
**A** installe, **B** remet à plus tard.

Tu viens d’une ancienne version de Floppy ou de slot. ? Sauvegarde ta carte, puis copie le contenu du
nouveau zip par-dessus. Tes jeux, tes sauvegardes et tes réglages restent. Ne range rien à toi dans
`System/`, qu’une mise à jour remplace.

*À venir, sur `console-build`* : après trois démarrages ratés d’une nouvelle version, la précédente
revient toute seule. Cette protection commence à la mise à jour qui suit celle qui l’apporte.

### Si ça ne marche pas

- **ADD FRONTEND TO SD CARD reste affiché.** BaseOS ne trouve pas Floppy. Vérifie que `System` est à la
  racine de la carte, et non dans un dossier `floppy-v3.0.4`. Avec une seule carte, laisse TF2 vide.
  Avec deux, Floppy doit être sur celle de TF2.
- **L’étagère est vide ou un jeu manque.** Vérifie le dossier, l’extension du fichier, et que le jeu
  n’est ni dans un `.zip` ni dans un sous-dossier.
- **La console ouvre toujours le même jeu et MENU maintenu ne fait rien.** Il n’y a qu’un jeu sur la
  carte. Éteins, ajoute-en un second, rallume.
- **Une alarme rouge dit que la carte refuse d’écrire.** Ta progression n’est pas enregistrée. Si
  l’écran le propose, **SELECT + START** tente de réparer la carte. Si l’alarme revient, copie `Saves/`
  et `States/` sur ton ordinateur et change de carte.
- **Rien ne s’affiche, ou BaseOS ne démarre pas.** Reprends l’étape 1 avec le
  [guide de BaseOS](https://github.com/pvaibhav/BaseOS/wiki/BaseOS-Install-Guide), qui a sa propre liste
  de questions.

## Nouveautés

| Disponible dans **Floppy 3.0.4** | En développement |
|---|---|
| Sélection et édition par lot sur l’étagère, meilleure recherche d’étiquettes et écran de démarrage Retro Game Corps. | Collections automatiques par série, sauvegardes mieux protégées, accès web plus sûr, retour automatique après une mise à jour ratée et PPSSPP 1.20.4 autonome sur `console-build`. Neo Geo sur `main`. |

[Notes de la version 3.0.4](https://github.com/Mikasway/floppy/releases/tag/v3.0.4) · [Branche console-build](https://github.com/Mikasway/floppy/tree/console-build)

Les nouveautés décrites d’ici à la partie *Synchro* sont sur `console-build`, pas encore dans une
version publiée. La synchro et Gamebit, eux, sont déjà dans la 3.0.4.

### Trois décors et leurs écrans de démarrage

Castlevania, The Legend of Zelda et Mario ont chacun un fond d’étagère et un écran de démarrage
assorti avec le logo officiel. Les trois décors sont installés et vérifiés sur la RG34XX-SP de test.
Quand la série est cochée dans [Collections automatiques](#collections-automatiques), son étagère
prend ce fond toute seule.

| Castlevania | The Legend of Zelda | Mario |
| :---: | :---: | :---: |
| ![Logo Floppy devant une abbaye sous la lune](.github/resources/pixel/boot-castlevania.png) | ![Logo Floppy au milieu d’une forêt et de ruines moussues](.github/resources/pixel/boot-zelda.png) | ![Logo Floppy au-dessus d’un pont et de collines en pixel art](.github/resources/pixel/boot-mario.png) |

### Menu PSP Floppy

Le prototype sur PPSSPP 1.20.4 autonome a été testé sur RG34XX-SP. **MENU** ouvre le panneau
Floppy, **Reprendre** rend la main au jeu et **Éjecter** revient à l’UMD sélectionné. On peut aussi y
sauvegarder ou charger un état et ouvrir le menu complet de PPSSPP. Ce menu reste en option. Pour
l’essayer, crée un fichier vide `Config/psp-pause-menu` sur la carte.

<p align="center"><img src=".github/resources/pixel/psp-menu.png" alt="Menu PSP Floppy sur RG34XX-SP, avec Reprendre et Éjecter" width="360"></p>

L’image montre le premier essai, avec deux boutons. Sur l’étagère, le disque remplit maintenant sa
coque UMD, et il garde sa taille entière quand on l’insère, comme les disques PS1.

### Des sauvegardes mieux protégées

- **Une copie d’abord.** Avant qu’un envoi depuis la page web, une synchro ou le chargement d’un vieil
  état ne remplace une sauvegarde, l’ancienne est gardée dans `Backups/`. Pour un jeu Game
  Boy, Game Boy Color ou GBA, sa fiche sur la page web montre ces copies, et *Rendre cette copie*
  remet celle que tu choisis. Pour les autres consoles, elles se remettent à la main ;
  lance ensuite le jeu en maintenant **A**.
- **Une carte qui refuse d’écrire.** La sauvegarde attend dans un abri, hors du volume des jeux, et
  revient dès que la carte l’accepte, même après une extinction. L’alarme nomme le fichier et la
  cause (*carte pleine*, par exemple), ou dit *ne pas éteindre* si l’abri n’a pas pu la prendre.
- **Un état chargé par erreur.** L’instant d’avant reste sur la carte jusqu’au prochain
  chargement. Il est dans *Menu en jeu > États*, sous le titre *Avant chargement*. PPSSPP garde ses propres états.
- **Une partie liée.** La sauvegarde est copiée dans `Backups/link/` au début, puis vérifiée toutes les
  5 secondes. Si le lien se coupe, Floppy le dit. *Votre sauvegarde est intacte* ne s’affiche
  qu’après relecture de la carte.

### Un accès web plus sûr

*Réglages > Outils > Gamebit*

La console affiche un QR code, une adresse et un PIN. Ouvre la page sur un téléphone ou un ordinateur
du même Wi-Fi pour gérer tes jeux Game Boy, Game Boy Color et GBA, leurs sauvegardes et leurs
étiquettes. Pour les autres consoles, *Outils > Fichiers* donne accès à la carte. La page est en
français si ton navigateur l’est.

- Un envoi de jeux coupé reprend là où il s’était arrêté, tant que Gamebit reste ouvert.
- L’espace libre est affiché, et un envoi trop gros est refusé avant de commencer.
- Un refus dit pourquoi : carte pleine, fichier trop gros, jeu ouvert sur la console…
- Après 5 PIN faux, l’appareil est bloqué. Rouvre Gamebit pour avoir un nouveau PIN.
- *Outils > Diagnostic* télécharge un rapport à relire, puis à joindre si tu demandes de l’aide. Il cite des noms de
  jeux, jamais un mot de passe, un nom de compte ou un nom de réseau Wi-Fi.

### Des écrans plus clairs

- La barre de slot est la même partout, avec des légendes courtes (*FIN*, *CHOIX*, *ÔTER*…) et plus
  aucun texte hors de l’écran, avec ou sans le mode pixel.
- Une étagère vide dit quoi faire : où copier des jeux, ou comment réafficher ceux qui sont masqués.
- Un jeu qui ne peut pas démarrer dit quel fichier manque et dans quel dossier le mettre : un BIOS, le
  fichier d’un `.cue` ou le premier disque d’un `.m3u`.
- Avec un compte RetroAchievements (*Réglages > Outils*), un compteur de trophées affiche en haut à
  droite de l’étagère les succès du jeu sélectionné.

## 🔗 Nouveau : la synchro entre consoles

*Réglages > Outils > Synchro*

Tu as peut-être plusieurs RG34XX SP, une dans le salon, une dans le sac, celle des enfants. **Floppy
les relie** : tu commences une partie sur l'une, tu la continues sur l'autre, sans câble, sans carte SD
à recopier, sans compte ni cloud. Tes données de jeu restent sur ton Wi-Fi.

**Une seule fois, pour lier deux consoles** (sur le même Wi-Fi) :

1. Sur la première : *Lier une console*. Un code à 4 chiffres s'affiche.
2. Sur l'autre : *Entrer un code*, et taper ce code.

Pour une troisième, recommencer depuis n'importe laquelle des deux. Ensuite **elles se
synchronisent toutes seules** dès qu'elles se retrouvent sur le même Wi-Fi : juste après chaque
partie, toutes les 10 minutes, ou tout de suite avec *Synchroniser*.

| Ce qui se synchronise | Comment |
|---|---|
| 💾 **Sauvegardes** | Changée sur une console, elle passe sur l'autre. Changée sur les deux, la plus récente gagne. Celle qui est remplacée est gardée dans `Backups/sync/`. |
| ⭐ **Favoris** et ✔️ **jeux terminés** | Ce qui est ajouté ou retiré d'un côté l'est aussi de l'autre. |
| 🔄 **Mises à jour de Floppy** | Les consoles se signalent les versions plus récentes sur le Wi-Fi. Le téléchargement de la mise à jour passe par GitHub et nécessite Internet. |

Pour la PSP, seul le dossier `Saves/PSP/SAVEDATA/` voyage entre les consoles. Les commandes,
les filtres et les états instantanés de PPSSPP restent propres à chaque appareil.

Rien ne bouge pendant qu'un jeu tourne, une sauvegarde supprimée n'est jamais supprimée sur l'autre
console, et seules les consoles liées avec le code se reconnaissent : le secret partagé ne passe
jamais en clair sur le réseau. *Délier cette console* la sort du groupe sans rien effacer.

## ✨ Nouveau : le mode pixel

Trois réglages pour faire de la console un petit objet pixel art, du démarrage jusqu'à l'étagère.

### 🕹️ Mode pixel

*Réglages > Étagère > Mode pixel*

Tout le texte de Floppy passe en **police pixel** : menus, légendes des boutons, barre d'état,
étiquettes. Les lettres sont dessinées à leur taille d'origine puis agrandies case par case, sans
lissage : elles restent nettes à toutes les tailles, avec les accents, le Œ et le −. Floppy redémarre
quand on change le réglage, comme pour la langue.

### 🌆 Fonds d'écran pixel art

*Réglages > Étagère > Fond d'écran*

<table>
<tr><td align="center"><img src="card/System/Wallpapers/Floppy.png" alt="Floppy" width="200"><br>Floppy</td><td align="center"><img src="card/System/Wallpapers/Cosmos.png" alt="Cosmos" width="200"><br>Cosmos</td><td align="center"><img src="card/System/Wallpapers/Cr%C3%A9puscule.png" alt="Crépuscule" width="200"><br>Crépuscule</td></tr>
<tr><td align="center"><img src="card/System/Wallpapers/D%C3%A9sert.png" alt="Désert" width="200"><br>Désert</td><td align="center"><img src="card/System/Wallpapers/For%C3%AAt.png" alt="Forêt" width="200"><br>Forêt</td><td align="center"><img src="card/System/Wallpapers/Montagnes.png" alt="Montagnes" width="200"><br>Montagnes</td></tr>
<tr><td align="center"><img src="card/System/Wallpapers/Ville%20la%20nuit.png" alt="Ville la nuit" width="200"><br>Ville la nuit</td><td align="center"><img src="card/System/Wallpapers/TechDweeb.png" alt="TechDweeb" width="200"><br>TechDweeb</td><td align="center"><img src="card/System/Wallpapers/Retro%20Game%20Corps.png" alt="Retro Game Corps" width="200"><br>Retro Game Corps</td></tr>
</table>

Les sept décors pixel art d’origine reviennent, de **Cosmos** à **Ville la nuit**.
**TechDweeb** et **Retro Game Corps** complètent la collection,
avec un cadrage dédié à l’écran 720 × 480. Une carte neuve s’ouvre sur **Floppy**.
Tes fonds personnels se placent dans `Wallpapers/`.

La façade suit la console de la cartouche sélectionnée. Neuf styles clair et sombre viennent
de [slot. for Android](https://github.com/Baggio94/slot-for-android), dont les façades NES et
Famicom distinctes. Sur **PlayStation 1**, on voit le logement du CD avec le moyeu
et le bloc optique. Sur **PSP**, le logement UMD laisse apparaître les rails et le
loquet. Les lecteurs sont vus de dessus, à vide, en thème clair et foncé. Le CD ou
l’UMD reste un élément séparé pendant l’animation d’insertion.

La planche montre les nouvelles façades optiques de la branche `main`.

<p align="center"><img src=".github/resources/pixel/facades.png" alt="Les onze façades Floppy, dont les lecteurs PS1 et PSP à vide en clair et foncé" width="100%"></p>

<a id="boot-logo"></a>

### 🚀 Écran de démarrage au choix

*Réglages > Système > Écran de démarrage*

<p align="center"><img src=".github/resources/pixel/demarrage.png" alt="Le logo Floppy et les variantes Pixel Aube, Pixel Nuit, Pixel Cosmos et Pixel Rétro" width="100%"></p>

| Choix | Ce qui s'affiche à l'allumage |
|---|---|
| **Floppy** | le logo de Floppy |
| **Original** | le logo d'origine de la console, que Floppy garde de côté |
| **Pixel Aube**, **Pixel Nuit**, **Pixel Cosmos**, **Pixel Rétro** | un des quatre écrans pixel art |
| **Retro Game Corps** | un hommage pixel art sur le tapis vert de la chaîne |
| **Castlevania**, **Mario**, **The Legend of Zelda** (`console-build`) | l'écran assorti au décor |

Le choix est écrit sur la partition de démarrage dès qu'on le change et s'affiche au prochain
allumage. Pour ajouter un écran, place un `.bmp` 24 bits dans `Bootscreens/` à la racine de la carte.
Floppy redimensionne l’image sans lissage pour remplir l’écran et la recadre au centre.
Un `Config/bootlogo.bmp` reste prioritaire sur ce réglage.

## Sur l'étagère, pareil pour toutes les consoles

| Touche | Action |
|---|---|
| **START** | choisir l'émulateur du jeu : la cartouche s'ouvre sur sa carte, Gauche / Droite déplace la puce, A garde le choix pour ce jeu |
| **SELECT** | le Studio : changer l'étiquette du jeu (vraie étiquette découpée dans une photo, jaquette, ou titre écrit à la main) |
| **X maintenu** | marquer le jeu **Terminé** : un ✔ jaune en pixel art s'affiche sur le jeu ; recommencer l'enlève |
| **Y** | favori |

Sur Super Nintendo, START propose Snes9x 2005 Plus (rapide) ou Snes9x (précis), comme mGBA / gpSP
sur GBA. Les consoles qui n'ont qu'un émulateur montrent leur puce seule. Chaque console a sa
carte : le circuit de la cartouche NES, SNES, Mega Drive, Master System ou Game Gear (avec les
contacts de son port), la carte mère de la PlayStation ou de la PSP pour un disque ou un UMD.
Comme sur GBA, la carte reste posée dans son support : le dos de la coque de la cartouche, à sa
couleur, ou le boîtier ouvert de la console (la PS1 grise et ses ports, la PSP et sa forme ovale).

*Terminé* est aussi dans le menu en jeu. Le nom de chaque console, en arrivant sur son étagère, dit
où tu en es : *SUPER NINTENDO · 3/36 TERMINÉS*.

### Collections automatiques

*Réglages > Étagère > Collections automatiques* (branche `console-build`)

Coche ce que tu veux voir sur le mur : **Terminés**, pour tes jeux finis, et chaque série dont tu as
au moins deux jeux (*The Legend of Zelda*, *Final Fantasy*…). Floppy reconnaît la série d'après le
nom du fichier et range ses jeux par date de sortie. En haut de l'étagère, un cadre affiche le nom de
la série, avec un emblème pour les plus connues.

Les étagères cochées suivent les Favoris : depuis ceux-ci, **L2 / R2** passent de l'une à l'autre. Une image
`Wallpapers/Collections/<nom>.png` sert de fond à l'étagère du même nom.

Les collections faites à la main de la version 3.0.4 disparaissent. Leurs fichiers `Collections/*.txt`
restent sur la carte, mais Floppy ne les lit plus. Si tu avais déjà des jeux terminés, l'étagère
**Terminés** est cochée d'office.

### Masquer des jeux ou une étagère

*SELECT maintenu* (branche `console-build`)

Maintiens **SELECT** sur l'étagère d'une console ou dans les Favoris : le jeu devant toi est coché.
Coche ou décoche les autres avec **A** (*CHOIX* / *ÔTER*), puis appuie sur **SELECT** (*VISIBLE*).

| Touche | Action |
|---|---|
| **X** | masquer les jeux cochés. Les ROMs et les sauvegardes restent sur la carte |
| **Y** | les montrer à nouveau |
| **START** | masquer l'étagère de la console ouverte, ou la montrer à nouveau |
| **B** | quitter (*FIN*) |

## Points forts

- 🔗 **Synchro locale** des sauvegardes, favoris et jeux terminés. Les consoles se signalent aussi
  les mises à jour disponibles. Voir [la synchro](#-nouveau--la-synchro-entre-consoles).
- 🎮 **Dix consoles, une seule étagère.** Game Boy, GBC, GBA, NES, SNES, Mega Drive, Master System,
  Game Gear, PS1 et PSP, avec les bons émulateurs déjà installés.
- 🧩 **De vraies cartouches.** Chaque jeu prend la forme et la couleur de sa cartouche d'origine,
  d'après sa région et son éditeur : NES ou Famicom (Namco, Konami…), SNES US ou Super Famicom,
  Mega Drive européenne, japonaise, EA, Accolade, Codemasters, Virtua Racing, Sonic & Knuckles,
  Master System ou Mark III… et Zelda en or.
- 🏷️ **De vraies étiquettes.** *Récupérer les images* découpe l'étiquette dans une photo de la vraie
  cartouche, la sérigraphie dans une photo du vrai disque PS1, et pose la photo du vrai UMD sur les
  jeux PSP. SELECT sur un jeu permet d'en choisir une autre.
- ✔️ **Jeux terminés** : X maintenu pose un ✔ jaune sur les jeux finis et compte, console par
  console, combien tu en as fini. Sur `console-build`, ils ont aussi leur étagère *Terminés*,
  à cocher dans les collections automatiques.
- 📚 **Collections automatiques** (`console-build`) : une étagère par série, dans l'ordre de sortie. Voir
  [les collections](#collections-automatiques).
- 💾 **Sauvegardes protégées** (`console-build`) : l'ancienne est copiée avant d'être remplacée. Voir
  [les sauvegardes](#des-sauvegardes-mieux-protégées).
- 🪄 **Cheats** : les codes de la base libretro (Game Genie, Action Replay, GameShark…)
  arrivent avec les images, et se cochent dans le menu en jeu.
- 🔌 **Une carte par console** : START ouvre la cartouche (ou le disque) sur le circuit de sa
  console, de la NES à la carte mère de la PSP.
- 🚀 **PSP avec rendu GPU.** Floppy revient à l’étagère quand on quitte PPSSPP.
- ⚡ **Rapide.** Processeur à fond pendant les jeux console, Snes9x 2005 par défaut sur SNES, rendu
  PS1 sur un second cœur, avance rapide réelle.
- 🖼️ **Filtres d'image** : Net, Brut, Lisse, Lignes, CRT, LCD 1x et LCD PSP, plein écran ou format
  d'origine. LCD 1x et LCD PSP marchent sur toutes les consoles, Game Boy, GBA et PSP comprises.
- 👾 **Mode pixel** avec police dédiée, neuf fonds pixel art et un écran de démarrage au choix.
- 🇫🇷 **En français**, ou en anglais au choix. Le menu de PPSSPP a son propre réglage de langue, en
  français au départ.
- 🔄 **Mises à jour depuis la console**, directement depuis ce dépôt.

## Consoles

| Console | Dossier | Émulateur | Sur l'étagère |
|---|---|---|---|
| **Game Boy / Color** | `GB` `GBC` | mGBA, Gambatte | cartouche Game Boy |
| **Game Boy Advance** | `GBA` | mGBA, gpSP | cartouche GBA |
| **NES / Famicom** | `NES` | FCEUmm ; Nestopia par défaut sur `console-build` | cartouche NES ou Famicom, avec sa vraie étiquette |
| **Super Nintendo** | `SNES` | Snes9x 2005 Plus (rapide) ou Snes9x (précis) | cartouche US ou Super Famicom / PAL |
| **Mega Drive / Genesis** | `MD` | Genesis Plus GX | cartouche de la région et de l'éditeur |
| **Master System** | `SMS` | Genesis Plus GX | cartouche Master System ou Mark III |
| **Game Gear** | `GG` | Genesis Plus GX | cartouche Game Gear |
| **PlayStation** | `PS1` | PCSX ReARMed | disque avec sa vraie sérigraphie |
| **PSP** | `PSP` | PPSSPP autonome (GPU), cœur PPSSPP en secours | UMD |
| **Neo Geo AES / MVS** (branche `main`) | `NEOGEO` | FinalBurn Neo (.zip), Geolith (.neo) | cartouche et façade Neo Geo |

- **Neo Geo** (branche `main`) : place les jeux dans `Games/NEOGEO/`. Floppy choisit le cœur selon le format.
  - **FinalBurn Neo** pour les romsets `.zip`. Garde le nom d’origine du fichier (par exemple `mslug.zip`) et utilise
    un romset compatible avec ta version du cœur. Place le BIOS `neogeo.zip` dans `BIOS/fbneo/`, sauf si ton romset
    inclut déjà le BIOS. Installe un cœur Linux ARM64 compatible avec ton Base OS dans `Cores/fbneo_libretro.so`
    à la racine de Floppy. Le dossier `Cores/` est conservé lors des mises à jour.
    [Documentation FinalBurn Neo](https://docs.libretro.com/library/fbneo/) · [Builds Linux ARM64 publiés par Libretro](https://buildbot.libretro.com/nightly/linux/aarch64/latest/)
  - **Geolith** pour les cartouches `.neo`. Place `aes.zip` ou `neogeo.zip` dans `BIOS/`.
    Floppy privilégie l’AES si les deux BIOS sont présents. En MVS, **SELECT** ajoute un crédit.
    Si une cartouche et un romset ont le même nom, Floppy conserve l’entrée `.neo`. Renomme la cartouche pour afficher les deux.
    [Documentation Geolith](https://docs.libretro.com/library/geolith/)
- **NES** : sur `console-build`, l'émulateur se choisit par jeu avec START. Un jeu qui a déjà des états
  sauvegardés sous FCEUmm y reste.
- **PlayStation** : changement de disque (`.m3u`, menu en jeu > Disque), sticks analogiques
  (manette DualShock), L2/R2, avance rapide (SELECT + R2). Sur `console-build`, un jeu en plusieurs
  disques s'affiche une seule fois, sous le nom de son `.m3u` placé dans le même dossier que les disques.
- **Mega Drive** : manette 6 boutons (L1/X/R1 = X/Y/Z, SELECT = Mode).
- **Super Nintendo** : l'émulateur se choisit par jeu avec START. Un jeu laissé en cours sous Snes9x y
  reste, pour garder sa sauvegarde de reprise.
- **PSP**. Floppy lance le PPSSPP d’Anbernic dans la version 3.0.4. La branche `console-build`
  fournit le PPSSPP 1.20.4 autonome compilé pour Floppy dans `System/PPSSPP`.
  S'il ne peut pas démarrer, Floppy repasse les jeux PSP sur son cœur intégré. Les sauvegardes et
  les réglages de PPSSPP sont dans `Saves/PSP` (`SAVEDATA`, `SYSTEM/ppsspp.ini`), les mêmes que
  ceux du cœur : une mise à jour n'y touche pas. En jeu, on retrouve les raccourcis de Floppy
  (SELECT + R1 / L1 pour sauvegarder / charger un état, R2 maintenu pour l'avance rapide) et le
  filtre choisi dans Floppy ; **MENU** ouvre le menu de PPSSPP, dont le dernier bouton, *Quitter*,
  ramène à Floppy.

## Images des jeux

*Réglages > Outils > Récupérer les images* (Wi-Fi) habille chaque jeu qui n'a pas encore d'image :

| Console | Image |
|---|---|
| NES, Famicom, SNES, Mega Drive, Master System, Game Gear | la vraie étiquette, découpée dans une photo de la cartouche de la bonne région |
| PlayStation | la vraie sérigraphie du disque (sinon la jaquette) |
| PSP | la photo du vrai UMD (sinon l'écran titre) |

*Remplacer les images*, juste en dessous, refait tout, images existantes comprises.
La recherche par titre prend en compte les variantes d’écriture (par exemple *Final Fantasy 7* et *Final Fantasy VII*), certains titres régionaux et la région du fichier. En cas d’ambiguïté, Floppy laisse l’étiquette à choisir dans le Studio.

SELECT ouvre le Studio. On peut aussi poser ses propres images dans `Labels/<CONSOLE>/<nom du jeu>.png`.
Les jaquettes et écrans titres viennent de libretro-thumbnails, ou de son miroir GitHub quand le
serveur de libretro ne répond pas.

## Cheats

*Récupérer les images* télécharge aussi les cheats de chaque jeu qui n'en a pas encore, depuis la
base de libretro (les fichiers `.cht` de RetroArch), dans `Cheats/<CONSOLE>/<nom du jeu>.cht`.
L'écran de fin dit combien de jeux ont reçu leurs cheats.
En jeu, **Menu > Cheats** liste les codes du jeu : A (ou Gauche / Droite) active ou coupe le code
sélectionné, L1 / R1 sautent d'une page, B revient au menu. Le choix est gardé dans le fichier et
les cheats actifs reviennent au prochain lancement du jeu.

On peut poser ses propres fichiers `.cht` (format RetroArch) au même endroit : ils ne sont jamais
remplacés. Les cheats marchent sur Game Boy, GBC, GBA, NES, SNES, Mega Drive, Master System,
Game Gear et PS1 ; la PSP passe par PPSSPP, qui a ses propres cheats. Ils sont coupés pendant une
partie en link.

## Commandes en jeu

| Touches | Action |
|---|---|
| **SELECT + A / B** | filtre d'image précédent / suivant |
| **SELECT + Y** | plein écran ⇄ format d'origine |
| **SELECT + R1 / L1** | sauvegarder / charger un état (PSP comprise) |
| **SELECT + R2** | avance rapide (PS1) ; sur PSP, **R2** maintenu |
| **Menu en jeu** | écran, filtres, disque (PS1), retour arrière, Cheats, Terminé… |
| **MENU** (PSP) | menu de PPSSPP ; *Quitter* ramène à Floppy |

## Sources et crédits

Floppy réunit le travail de beaucoup de monde :

- **[slot.](https://github.com/slot-cfw/slot)** (Brandon Kowalski, slot-cfw) : merci pour l'input
  de départ, l'art de [Markus](https://github.com/MarkusMaribu) et **BaseOS**, le système sur lequel
  Floppy tourne.
- **[slot. for Android](https://github.com/Baggio94/slot-for-android)** (Baggio94) : les moules des
  cartouches NES / Famicom, Super Nintendo, Mega Drive, Master System et Game Gear, dessinés par
  Siham d'après les captures *support-2D* de [ScreenScraper](https://www.screenscraper.fr), et le
  choix de la forme et de la couleur de chaque cartouche (`home.rs`, `famicom.tsv`,
  `home_shells.tsv`).
- **[slot.ps1](https://github.com/gmaster1998/slot.ps1)** (gmaster1998) : le point de départ de la
  prise en charge de la PlayStation et de la Super Nintendo.
- **[Slot. for the TrimUI Brick](https://github.com/LordNordyx/Slot-Brick)** (LordNordyx) : les cœurs
  FCEUmm, Snes9x et PCSX ReARMed précompilés, les listes de photos NES, Famicom, SNES et PS1, la
  méthode de découpage des étiquettes et son générateur de listes (adapté ici dans
  `tools/make-cart-labels.py` pour la PSP et les consoles Sega), la recherche des noms de jeux
  (`thumbs.rs`).
- **[Anbernic H700 StockOS Modification](https://github.com/cbepx-me/Anbernic-H700-RG-xx-StockOS-Modification)**
  (cbepx-me) : la référence qui a montré comment l'OS Anbernic lance son PPSSPP.
- **L'OS d'origine Anbernic** : le PPSSPP autonome, sa SDL avec le pilote « mali » et sa
  configuration. Le pilote GPU Mali, propriétaire, n'est pas publié ici.
- Émulateurs : [mGBA](https://github.com/mgba-emu/mgba), [gpSP](https://github.com/libretro/gpsp),
  [Gambatte](https://github.com/libretro/gambatte-libretro),
  [FCEUmm](https://github.com/libretro/libretro-fceumm),
  [Nestopia UE](https://github.com/libretro/nestopia), [Snes9x](https://github.com/libretro/snes9x),
  [Snes9x 2005](https://github.com/libretro/snes9x2005) (compilé pour le H700),
  [Genesis Plus GX](https://github.com/libretro/Genesis-Plus-GX) (Eke-Eke, Charles MacDonald ;
  compilé pour le H700, licence non commerciale),
  [PCSX ReARMed](https://github.com/libretro/pcsx_rearmed),
  [PPSSPP](https://github.com/hrydgard/ppsspp) v1.20.4 (compilé pour le H700, avec le correctif de
  `cores/ppsspp`).
- Images : la [LaunchBox Games Database](https://gamesdb.launchbox-app.com) (photos de cartouches,
  de disques et d'UMD) et [libretro-thumbnails](https://github.com/libretro-thumbnails/libretro-thumbnails)
  (jaquettes et écrans titres). Les photos sont téléchargées par la console et restent la propriété
  de leurs auteurs.
- Filtres : lcd1x de jdgleaver (d'après lcd3x de Gigaherz) et psp_color de hunterk et Pokefan531.
- Police du mode pixel : [Jersey 10](https://github.com/scfried/soft-type-jersey) (The Soft Type
  Project, licence SIL OFL 1.1), avec son em ajusté pour tomber sur la grille de pixels ; renommée
  « Floppy Pixel » comme le demande la licence.
- Fonds d'écran et écrans de démarrage pixel art : illustrations originales pour Floppy,
  générées avec ImageGen et adaptées à la définition de l'écran.

Le détail des licences est dans `System/licenses/` de chaque release. Floppy est un projet
indépendant, sans lien avec les auteurs de slot. ni avec Anbernic.

## Développement

- Construire et publier une release : `tools/make-release.sh VERSION [BASE]` produit le zip et
  `versions.json` ; une branche `release-vVERSION` qui les contient est publiée par le workflow
  *Publish release*, puis supprimée. Avant la première publication, indique en deuxième argument le dossier ou le ZIP de base local. Ajoute aussi `release-notes.md` à la branche de publication.
- Refaire les listes de photos d'étiquettes : pousser une branche `cart-labels-*` ; le workflow
  *Cart label lists* lance `tools/make-cart-labels.py` et y ajoute les listes et des photos
  d'exemple pour vérifier les découpes.
- Le cœur PPSSPP libretro se construit avec `cores/ppsspp/build.sh`.
- Voir `tools/pixel-art/README.md` pour les formats des fonds d'écran et des logos.
