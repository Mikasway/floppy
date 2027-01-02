<h1 align="center"><img src=".github/resources/floppy-logo.png" alt="Floppy" width="152"></h1>

<p align="center">
<b>Tes cartouches sur une étagère. Tes sauvegardes d’une console à l’autre.</b><br>
Une interface de rétrogaming pour l’Anbernic RG34XX SP, sous BaseOS.<br>
<a href="README.md">English</a>
</p>

<p align="center"><img src=".github/resources/floppy-shelf.gif" alt="L’étagère de Floppy en mode pixel : des cartouches Super Nintendo défilent, puis une cartouche Mega Drive entre dans la fente" width="720"></p>

<p align="center"><sub>L’étagère en mode pixel, à la taille de l’écran de la RG34XX SP. Image d’une version de développement : la barre du bas peut être différente dans celle que tu télécharges.</sub></p>

<p align="center"><a href="https://github.com/Mikasway/floppy/releases/download/v3.0.4/floppy-v3.0.4-h700.zip"><img src=".github/resources/telecharger-fr.png" alt="Télécharger Floppy 3.0.4" width="320"></a></p>

<p align="center">Version 3.0.4 pour RG34XX SP · <a href="https://github.com/Mikasway/floppy/releases/tag/v3.0.4">Notes de version</a> · Gratuit, sous licence <a href="LICENSE">GPL-3.0</a></p>

<p align="center">Fait pour la <b>RG34XX SP d’Anbernic</b> (puce H700), la seule console prise en charge aujourd’hui. Les autres consoles H700 sont prévues, pas encore disponibles.</p>

<p align="center">
<a href="#installation"><b>Installer</b></a> ·
<a href="#-nouveau--la-synchro-entre-consoles"><b>Synchro</b></a> ·
<a href="#-nouveau--le-mode-pixel"><b>Mode pixel</b></a> ·
<a href="#consoles"><b>Consoles</b></a> ·
<a href="#feuille-de-route"><b>Feuille de route</b></a> ·
<a href="#en-préparation"><b>En préparation</b></a> ·
<a href="#sources-et-crédits"><b>Crédits</b></a>
</p>

Dans Floppy, chaque jeu est une **cartouche sur une étagère** : tu la choisis, tu l’insères, tu joues.

## Points forts

- **De vraies cartouches, de vraies étiquettes.** Chaque jeu prend la forme et la couleur de sa cartouche,
  de son disque ou de son UMD d’origine. Son étiquette se télécharge en Wi-Fi.
- **Dix consoles, une seule étagère.** Game Boy, Game Boy Color, GBA, NES, Super Nintendo, Mega Drive,
  Master System, Game Gear, PlayStation et PSP, avec les émulateurs déjà installés.
- **La synchro entre consoles.** Sauvegardes, favoris et jeux terminés passent d’une console à l’autre
  sur ton Wi-Fi, sans compte ni cloud. [Voir la synchro](#-nouveau--la-synchro-entre-consoles).
- **Le mode pixel.** Une police dédiée, neuf fonds et des écrans de démarrage en pixel art.
  [Voir le mode pixel](#-nouveau--le-mode-pixel).
- **Tout pour jouer.** Filtres d’image, états, avance rapide, cheats, et une coche sur les jeux terminés.

<details>
<summary><b>Tout le reste, en détail</b></summary>

- **La forme exacte.** D’après la région et l’éditeur du jeu : NES ou Famicom (Namco, Konami…), SNES US ou
  Super Famicom, Mega Drive européenne, japonaise, EA, Accolade, Codemasters, Virtua Racing, Sonic & Knuckles,
  Master System ou Mark III… et Zelda en or.
- **Les étiquettes.** *Récupérer les images* découpe l’étiquette dans une photo de la vraie cartouche, la
  sérigraphie dans une photo du vrai disque PS1, et pose la photo du vrai UMD sur les jeux PSP.
- **Jeux terminés.** X maintenu pose une coche jaune en pixel art, et Floppy compte, console par console,
  combien tu en as fini.
- **Une carte par console.** START ouvre la cartouche ou le disque sur le circuit de sa console, de la NES à
  la carte mère de la PSP.
- **PSP avec rendu GPU.** Floppy revient à l’étagère quand tu quittes PPSSPP.
- **Rapide.** Processeur à fond pendant les jeux console, Snes9x 2005 par défaut sur SNES, rendu PS1 sur un
  second cœur, avance rapide réelle.
- **Filtres d’image.** Net, Brut, Lisse, Lignes, CRT, LCD 1x et LCD PSP, plein écran ou format d’origine.
  LCD 1x et LCD PSP marchent sur toutes les consoles, Game Boy, GBA et PSP comprises.
- **En français**, ou en anglais au choix. Le menu de PPSSPP a son propre réglage de langue, en français au
  départ.
- **Mises à jour depuis la console**, directement depuis ce dépôt.

</details>

**Ce que tu télécharges aujourd’hui** : tout ce que décrit cette page est dans la version 3.0.4, sauf les
parties [Feuille de route](#feuille-de-route) et [En préparation](#en-préparation), et la barre du bas sur les deux images d’étagère.

Merci à [@RetroGameCorps](https://www.youtube.com/@RetroGameCorps) et à
[@TechDweeb](https://www.youtube.com/@TechDweeb), qui m’ont donné envie de me lancer.
[Leur clin d’œil est plus bas](#merci).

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
- **Neo Geo** : pas dans la 3.0.4. Voir [En préparation](#neo-geo).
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

## 🔗 Nouveau : la synchro entre consoles

*Réglages > Outils > Synchro*

Tu as peut-être plusieurs RG34XX SP, une dans le salon, une dans le sac, celle des enfants. **Floppy
les relie** : tu commences une partie sur l’une, tu la continues sur l’autre, sans câble, sans carte SD
à recopier, sans compte ni cloud. Tes données de jeu restent sur ton Wi-Fi.

**Une seule fois, pour lier deux consoles** (sur le même Wi-Fi) :

1. Sur la première : *Lier une console*. Un code à 4 chiffres s’affiche.
2. Sur l’autre : *Entrer un code*, et tape ce code.

Pour une troisième, recommence depuis n’importe laquelle des deux. Ensuite **elles se
synchronisent toutes seules** dès qu’elles se retrouvent sur le même Wi-Fi : juste après chaque
partie, toutes les 10 minutes, ou tout de suite avec *Synchroniser*.

| Ce qui se synchronise | Comment |
|---|---|
| **Sauvegardes** | Changée sur une console, elle passe sur l’autre. Changée sur les deux, la plus récente gagne. Celle qui est remplacée est gardée dans `Backups/sync/`. |
| **Favoris** et **jeux terminés** | Ce qui est ajouté ou retiré d’un côté l’est aussi de l’autre. |
| **Mises à jour de Floppy** | Les consoles se signalent les versions plus récentes sur le Wi-Fi. Le téléchargement de la mise à jour passe par GitHub et nécessite Internet. |

Pour la PSP, seul le dossier `Saves/PSP/SAVEDATA/` voyage entre les consoles. Les commandes,
les filtres et les états instantanés de PPSSPP restent propres à chaque appareil.

Rien ne bouge pendant qu’un jeu tourne, une sauvegarde supprimée n’est jamais supprimée sur l’autre
console, et seules les consoles liées avec le code se reconnaissent : le secret partagé ne passe
jamais en clair sur le réseau. *Délier cette console* la sort du groupe sans rien effacer.

## ✨ Nouveau : le mode pixel

Trois réglages pour faire de la console un petit objet pixel art, du démarrage jusqu’à l’étagère.

### 🕹️ Mode pixel

*Réglages > Étagère > Mode pixel*

Tout le texte de Floppy passe en **police pixel** : menus, légendes des boutons, barre d’état,
étiquettes. Les lettres sont dessinées à leur taille d’origine puis agrandies case par case, sans
lissage : elles restent nettes à toutes les tailles, avec les accents, le Œ et le −. Floppy redémarre
quand tu changes le réglage, comme pour la langue.

<p align="center"><img src=".github/resources/pixel/etagere-gba.png" alt="Une cartouche GBA sur l’étagère en mode pixel, devant le fond Forêt" width="720"></p>

<p align="center"><sub>Le mode pixel sur le fond Forêt. Version de développement : la barre du bas peut être différente dans la tienne.</sub></p>

### 🌆 Fonds d’écran pixel art

*Réglages > Étagère > Fond d’écran*

<table>
<tr><td width="33%" align="center" valign="top"><img src="card/System/Wallpapers/Floppy.png" alt="Floppy" width="240"><br>Floppy</td><td width="33%" align="center" valign="top"><img src="card/System/Wallpapers/Cosmos.png" alt="Cosmos" width="240"><br>Cosmos</td><td width="33%" align="center" valign="top"><img src="card/System/Wallpapers/Cr%C3%A9puscule.png" alt="Crépuscule" width="240"><br>Crépuscule</td></tr>
<tr><td width="33%" align="center" valign="top"><img src="card/System/Wallpapers/D%C3%A9sert.png" alt="Désert" width="240"><br>Désert</td><td width="33%" align="center" valign="top"><img src="card/System/Wallpapers/For%C3%AAt.png" alt="Forêt" width="240"><br>Forêt</td><td width="33%" align="center" valign="top"><img src="card/System/Wallpapers/Montagnes.png" alt="Montagnes" width="240"><br>Montagnes</td></tr>
<tr><td width="33%" align="center" valign="top"><img src="card/System/Wallpapers/Ville%20la%20nuit.png" alt="Ville la nuit" width="240"><br>Ville la nuit</td><td width="33%" align="center" valign="top"><img src="card/System/Wallpapers/Formats/720x480/TechDweeb.png" alt="TechDweeb" width="240"><br>TechDweeb</td><td width="33%" align="center" valign="top"><img src="card/System/Wallpapers/Formats/720x480/Retro%20Game%20Corps.png" alt="Retro Game Corps" width="240"><br>Retro Game Corps</td></tr>
</table>

Une carte neuve s’ouvre sur **Floppy**. **TechDweeb** et **Retro Game Corps** ont un cadrage dédié à l’écran
720 × 480.
Tes fonds personnels se placent dans `Wallpapers/`.

La façade suit la console de la cartouche sélectionnée. Neuf styles clair et sombre viennent
de [slot. for Android](https://github.com/Baggio94/slot-for-android), dont les façades NES et
Famicom distinctes. Floppy ajoute les siennes pour la PlayStation et la PSP.

<a id="boot-logo"></a>

### 🚀 Écran de démarrage au choix

*Réglages > Système > Écran de démarrage*

<p align="center"><img src=".github/resources/pixel/demarrage.png" alt="Le logo Floppy et les variantes Pixel Aube, Pixel Nuit, Pixel Cosmos et Pixel Rétro" width="100%"></p>

| Choix | Ce qui s’affiche à l’allumage |
|---|---|
| **Floppy** | le logo de Floppy |
| **Original** | le logo d’origine de la console, que Floppy garde de côté |
| **Pixel Aube**, **Pixel Nuit**, **Pixel Cosmos**, **Pixel Rétro** | un des quatre écrans pixel art |
| **Retro Game Corps** | un hommage pixel art sur le tapis vert de la chaîne |

Le choix est écrit sur la partition de démarrage dès que tu le changes et s’affiche au prochain
allumage. Pour ajouter un écran, place un `.bmp` 24 bits dans `Bootscreens/` à la racine de la carte.
Floppy redimensionne l’image sans lissage pour remplir l’écran et la recadre au centre.
Un `Config/bootlogo.bmp` reste prioritaire sur ce réglage.

## Consoles

| Console | Dossier | Émulateur |
|---|---|---|
| **Game Boy / Color** | `GB` `GBC` | mGBA, Gambatte |
| **Game Boy Advance** | `GBA` | mGBA, gpSP |
| **NES / Famicom** | `NES` | FCEUmm |
| **Super Nintendo** | `SNES` | Snes9x 2005 Plus (rapide) ou Snes9x (précis) |
| **Mega Drive / Genesis** | `MD` | Genesis Plus GX |
| **Master System** | `SMS` | Genesis Plus GX |
| **Game Gear** | `GG` | Genesis Plus GX |
| **PlayStation** | `PS1` | PCSX ReARMed |
| **PSP** | `PSP` | PPSSPP d’Anbernic (GPU), cœur PPSSPP en secours |

<details>
<summary><b>Réglages propres à la PlayStation, la Mega Drive, la Super Nintendo et la PSP</b></summary>

- **PlayStation** : changement de disque (`.m3u`, menu en jeu > Disque), sticks analogiques (manette
  DualShock), L2/R2, avance rapide (SELECT + R2).
- **Mega Drive** : manette 6 boutons (L1/X/R1 = X/Y/Z, SELECT = Mode).
- **Super Nintendo** : l’émulateur se choisit par jeu avec START. Un jeu laissé en cours sous Snes9x y reste,
  pour garder sa sauvegarde de reprise.
- **PSP** : Floppy lance le PPSSPP d’Anbernic, livré dans `System/PPSSPP`. S’il ne peut pas démarrer, Floppy
  repasse les jeux PSP sur son cœur intégré. Les sauvegardes et les réglages sont dans `Saves/PSP`
  (`SAVEDATA`, `SYSTEM/ppsspp.ini`), les mêmes que ceux du cœur : une mise à jour n’y touche pas. En jeu, tu
  retrouves les raccourcis de Floppy et le filtre choisi dans Floppy. **MENU** ouvre le menu de PPSSPP, dont
  le dernier bouton, *Quitter*, ramène à Floppy.

</details>

## Sur l’étagère, pareil pour toutes les consoles

| Touche | Action |
|---|---|
| **START** | choisir l’émulateur du jeu : la cartouche s’ouvre sur sa carte, Gauche / Droite déplace la puce, A garde le choix pour ce jeu |
| **SELECT** | le Studio : changer l’étiquette du jeu (vraie étiquette découpée dans une photo, jaquette, ou titre écrit à la main) |
| **X maintenu** | marquer le jeu **Terminé** : une coche jaune en pixel art s’affiche sur le jeu ; recommencer l’enlève |
| **Y** | favori |
| **Y maintenu** | ajouter à une collection, ou retirer le jeu de la collection ouverte |

*Terminé* est aussi dans le menu en jeu. Le nom de chaque console, en arrivant sur son étagère, dit
où tu en es : *SUPER NINTENDO · 3/36 TERMINÉS*.

<details>
<summary><b>Ce que montre START</b></summary>

Sur Super Nintendo, START propose Snes9x 2005 Plus (rapide) ou Snes9x (précis), comme mGBA / gpSP
sur GBA. Les consoles qui n’ont qu’un émulateur montrent leur puce seule. Chaque console a sa
carte : le circuit de la cartouche NES, SNES, Mega Drive, Master System ou Game Gear (avec les
contacts de son port), la carte mère de la PlayStation ou de la PSP pour un disque ou un UMD.
Comme sur GBA, la carte reste posée dans son support : le dos de la coque de la cartouche, à sa
couleur, ou le boîtier ouvert de la console (la PS1 grise et ses ports, la PSP et sa forme ovale).

</details>

## Commandes en jeu

| Touches | Action |
|---|---|
| **SELECT + A / B** | filtre d’image précédent / suivant |
| **SELECT + Y** | plein écran ⇄ format d’origine |
| **SELECT + R1 / L1** | sauvegarder / charger un état (PSP comprise) |
| **SELECT + R2** | avance rapide (PS1) ; sur PSP, **R2** maintenu |
| **Menu en jeu** | écran, filtres, disque (PS1), retour arrière, Cheats, Terminé… |
| **MENU** (PSP) | menu de PPSSPP ; *Quitter* ramène à Floppy |

## Images des jeux

<details>
<summary><b>D’où viennent les étiquettes, et comment mettre les tiennes</b></summary>

*Réglages > Outils > Récupérer les images* (Wi-Fi) habille chaque jeu qui n’a pas encore d’image :

| Console | Image |
|---|---|
| NES, Famicom, SNES, Mega Drive, Master System, Game Gear | la vraie étiquette, découpée dans une photo de la cartouche de la bonne région |
| PlayStation | la vraie sérigraphie du disque (sinon la jaquette) |
| PSP | la photo du vrai UMD (sinon l’écran titre) |

*Remplacer les images*, juste en dessous, refait tout, images existantes comprises.
La recherche par titre prend en compte les variantes d’écriture (par exemple *Final Fantasy 7* et *Final Fantasy VII*), certains titres régionaux et la région du fichier. En cas d’ambiguïté, Floppy laisse l’étiquette à choisir dans le Studio.

SELECT ouvre le Studio. On peut aussi poser ses propres images dans `Labels/<CONSOLE>/<nom du jeu>.png`.
Les jaquettes et écrans titres viennent de libretro-thumbnails, ou de son miroir GitHub quand le
serveur de libretro ne répond pas.

</details>

## Cheats

<details>
<summary><b>Les récupérer, les activer, ajouter les tiens</b></summary>

*Récupérer les images* télécharge aussi les cheats de chaque jeu qui n’en a pas encore, depuis la
base de libretro (les fichiers `.cht` de RetroArch), dans `Cheats/<CONSOLE>/<nom du jeu>.cht`.
L’écran de fin dit combien de jeux ont reçu leurs cheats.
En jeu, **Menu > Cheats** liste les codes du jeu : A (ou Gauche / Droite) active ou coupe le code
sélectionné, L1 / R1 sautent d’une page, B revient au menu. Le choix est gardé dans le fichier et
les cheats actifs reviennent au prochain lancement du jeu.

On peut poser ses propres fichiers `.cht` (format RetroArch) au même endroit : ils ne sont jamais
remplacés. Les cheats marchent sur Game Boy, GBC, GBA, NES, SNES, Mega Drive, Master System,
Game Gear et PS1 ; la PSP passe par PPSSPP, qui a ses propres cheats. Ils sont coupés pendant une
partie en link.

</details>

## Gamebit, la page web

<details>
<summary><b>Gérer tes jeux depuis un navigateur</b></summary>

*Réglages > Outils > Gamebit*

La console affiche un QR code, une adresse et un PIN. Ouvre la page sur un téléphone ou un ordinateur
du même Wi-Fi pour gérer tes jeux Game Boy, Game Boy Color et GBA, leurs sauvegardes et leurs
étiquettes. Pour les autres consoles, *Outils > Fichiers* donne accès à la carte.

</details>

## Feuille de route

Tout ce qui est prévu pour Floppy, idée par idée, et où en est chacune. Ce qui est fait n’est pas dans la version
3.0.4 : ça arrivera avec la prochaine. Il n’y a pas de dates ici, et la liste peut changer en route.

<!-- roadmap:start -->
**Mise à jour : 2 janvier 2027**

✅ **49 faits**, dans la prochaine version · 🔨 **22 en cours** · 📝 **4 à venir**

<details open>
<summary><b>Tes sauvegardes</b> · ✅ 6 · 🔨 1</summary>

- ✅ **Choisir entre deux sauvegardes.** Quand un jeu a avancé sur deux consoles, Floppy demande laquelle jouer et garde l’autre.
- ✅ **Revenir à une ancienne sauvegarde.** Floppy garde des copies de tes parties, et tu remets celle que tu veux.
- ✅ **Retrouver un moment de la partie.** Revenir au début de ta session ou juste avant un chargement, avec une petite image datée.
- ✅ **Des mises à jour avec retour arrière.** Si une nouvelle version ne démarre pas, la précédente revient toute seule.
- ✅ **Le sac de déménagement.** Sauvegardes, favoris, jeux terminés, historique, temps de jeu et réglages dans un seul fichier, à sortir et à rentrer par la page web.
- ✅ **Reprendre une ancienne carte.** Récupérer favoris, historique et sauvegardes d’une autre carte, sans rien y écrire.
- 🔨 **Savoir quelle sauvegarde a échoué.** Si la carte refuse une sauvegarde, l’alarme dit de quel jeu il s’agit et pourquoi.<br>*Déjà là :* l’alarme dit quel jeu et pourquoi, nomme chaque sauvegarde refusée l’une après l’autre et te dit quand la carte est retirée ; un jeu PSP ou un jeu PC prévient avant de partir si la carte est pleine ou bloquée, et dit au retour si une sauvegarde manque ; la sauvegarde d’un jeu Neo Geo, en `.zip` ou en `.neo`, est gardée si la carte est pleine, puis écrite dès que la place revient ; les disquettes Famicom et les jeux DS disent aussi une sauvegarde laissée vide ou coupée ; une copie ancienne ne passe plus pour la dernière ; un état rapide que la carte refuse est gardé en mémoire et réessayé ; Floppy ne s’éteint pas sur la seule copie d’une sauvegarde ou d’un état rapide. *Reste :* un essai sur la console avec un jeu Neo Geo en `.neo`.

</details>

<details>
<summary><b>L’étagère et tes jeux</b> · ✅ 10</summary>

- ✅ **Vérifier les jeux.** La console repère les jeux incomplets avant que tu les lances.
- ✅ **Rechercher un jeu.** Tape un titre : Floppy cherche sur toutes les consoles et t’amène au jeu.
- ✅ **Trier l’étagère selon tes habitudes.** Mettre devant les jeux auxquels tu joues vraiment.
- ✅ **Tirer un jeu au sort.** Maintiens B sur l’étagère : elle glisse jusqu’à un jeu au hasard.
- ✅ **Créer tes collections.** Mélanger des jeux de plusieurs consoles, choisir leur ordre et une couverture. Un mur montre tes favoris en grand et toutes tes collections.
- ✅ **Ranger les jeux par statut.** À essayer, En cours et En pause, en plus de Terminé.
- ✅ **Une vue en liste ou en grille.** Au choix pour chaque étagère. Les cartouches restent la vue de départ.
- ✅ **La boîte mystère.** Cinq minutes sur un jeu jamais lancé, puis tu le gardes ou tu passes au suivant.
- ✅ **Le bilan de l’année.** Les jeux lancés dans l’année, ceux que tu as terminés et ton temps par console. Tu peux le désactiver.
- ✅ **Fluidifier le défilement rapide sur PS1.** Maintiens Gauche ou Droite pour parcourir l’étagère. Floppy charge les jaquettes sans attendre pour afficher la prochaine image. Vérifié sur PS1, GBA et PSP.

</details>

<details open>
<summary><b>Entre consoles, ordinateur et téléphone</b> · ✅ 4 · 🔨 2</summary>

- ✅ **Tes parties sur ton serveur RomM.** Les jeux arrivent de ton serveur, et tes sauvegardes y sont gardées : elles partent après la partie et reviennent sur tes autres consoles.
- ✅ **Reprendre un envoi coupé.** Un envoi depuis la page web repart là où il s’était arrêté, et la place libre est affichée.
- ✅ **Gérer tes jeux depuis le téléphone.** Donner un statut, mettre en favori ou ranger dans une collection plusieurs jeux à la fois depuis la page web.
- ✅ **Importer une bibliothèque existante.** Reprendre les images et les descriptions préparées pour une autre interface.
- 🔨 **Synchroniser tes choix.** Tes listes et tes notes te suivent d’une console à l’autre.<br>*Déjà là :* les favoris, les jeux terminés, les notes, les statuts, les jeux masqués et le temps de jeu. *Reste :* un essai entre deux consoles.
- 🔨 **Sauvegarder sur un ordinateur.** Tes parties copiées automatiquement vers un ordinateur ou un disque de la maison.<br>*Déjà là :* la copie vers un disque réseau WebDAV, à régler dans Gamebit, essayée depuis la console vers un serveur d’essai sur un ordinateur : 139 fichiers copiés, tous identiques, et la copie a repris toute seule après une pause. *Reste :* un essai avec un vrai disque réseau du commerce.

</details>

<details open>
<summary><b>Pendant la partie</b> · ✅ 8 · 🔨 3</summary>

- ✅ **Le même menu en jeu partout.** Reprendre, Sauvegarder, Charger, Plus et Éjecter, toujours à la même place. Sur PSP aussi, avec la date et l’image de chaque sauvegarde.
- ✅ **Notes et livrets.** Écrire une note sur un jeu et lire son livret en images, page par page, sans quitter la partie.
- ✅ **Plus d’ancienne image au lancement.** Un jeu qui charge ne montre jamais l’image du jeu précédent.
- ✅ **Voir les commandes à la demande.** Les boutons utiles de chaque écran et les raccourcis du jeu, quand tu les demandes.
- ✅ **Le mode hardcore des succès.** Pour jouer sans états ni aides. Le mode normal reste celui de départ, et les points comptent en mode normal.
- ✅ **Des boutons réactifs sans ralentir.** Floppy réduit de lui-même le réglage de réactivité si un jeu n’arrive plus à suivre.
- ✅ **Un rembobinage plus léger.** Revenir en arrière sans ralentir le jeu. S’il est trop lourd, Floppy le dit.
- ✅ **De l’aide quand tu es bloqué.** Un guide gardé sur la carte d’abord. Rien n’est envoyé sans ton accord.
- 🔨 **Jouer une traduction sans toucher au jeu.** La version traduite ou modifiée se pose à côté de l’original, avec ses propres sauvegardes.<br>*Déjà là :* les consoles à cartouche, la DS et la Neo Geo (`.neo`), avec les formats `.bps`, `.ups` et `.ips` ; la version traduite a ses propres succès. La DS et la Neo Geo ont été essayées sur la console avec des patchs d’essai sur des jeux amateurs libres. *Reste :* un essai avec de vraies traductions DS et Neo Geo.
- 🔨 **Des réglages prêts pour chaque jeu.** Les jeux exigeants démarrent avec les bons réglages. Ton choix passe toujours avant.<br>*Déjà là :* des réglages de départ pour la PSP. *Reste :* des réglages par jeu, avec la mention « Réglé pour ce jeu ».
- 🔨 **Des succès sur les jeux en disque.** La PlayStation d’abord, puis la PSP, la DS et la Dreamcast.<br>*Déjà là :* les jeux PlayStation, PSP, DS et Dreamcast ; un succès PSP gagné en jeu sur la console. *Reste :* l’envoi au site avec un vrai compte.

</details>

<details>
<summary><b>Boîtes, disques et étiquettes</b> · ✅ 7</summary>

- ✅ **Des disques à leur vraie taille.** Le disque PlayStation et l’UMD gardent leur taille en entrant dans la fente.
- ✅ **Retourner la boîte.** Voir la tranche, le dos et le livret d’un jeu.
- ✅ **Un dos de boîte vivant.** Ton équipe, tes badges et ton temps de jeu, lus dans ta sauvegarde. Pour commencer : Pokémon Rouge, Bleu, Jaune, Or et Argent, en version anglaise.
- ✅ **Un boîtier PlayStation transparent.** Un boîtier cristal avec sa charnière et une jaquette plus grande.
- ✅ **Personnaliser la cartouche.** Teinte, plastique transparent, paillettes et reflets, avec retour à l’original.
- ✅ **Des images plus nettes.** Les étiquettes de cartouche gardent leurs détails à la taille de l’écran, et les jaquettes PlayStation et Dreamcast sont recadrées une par une.
- ✅ **Plus de choix pour les images.** Choisir d’où vient l’image d’un jeu, avec sa région. Tes choix à la main sont gardés.

</details>

<details open>
<summary><b>Nouvelles consoles et nouveaux jeux</b> · ✅ 3 · 🔨 2 · 📝 1</summary>

- ✅ **Savoir ce que ta console peut lire.** Les formats acceptés et les fichiers à ajouter, console par console.
- ✅ **Jouer à la Nintendo DS sur un seul écran.** Les deux écrans tiennent sur celui de la console, et L2 les échange. Sans écran tactile, un stick déplace une flèche et R2 touche. Sur une console à deux sticks, certains jeux prévus pour le stylet, comme Zelda Phantom Hourglass, se jouent au stick. Les jeux qui ont plusieurs langues suivent celle de Floppy.
- ✅ **Le vrai nom des jeux Neo Geo.** L’étagère affiche « Blazing Star » au lieu du nom de fichier `BLAZSTAR`. Le fichier, lui, ne change pas.
- 🔨 **Jeux PC et jeux indépendants.** Des jeux portés sur la console, avec retour à l’étagère quand tu les quittes.<br>*Déjà là :* l’étagère PortMaster et deux jeux, et une étagère pour les jeux TIC-80, essayée sur la console. *Reste :* les jeux d’aventure et d’autres petites consoles imaginaires.
- 🔨 **Ajouter la Dreamcast sur H700.** Intégrer le cœur libretro Nodosumi, lancer les jeux depuis l’étagère et valider sur RG34XX SP les commandes, les sauvegardes et les performances.<br>*Déjà là :* le moteur Nodosumi, l’étagère, les jeux dans leur boîtier, une carte mémoire gardée pour chaque jeu, et trois jeux essayés en jeu à 59 images par seconde, sauvegardes comprises. Les trous de son au chargement sont plus courts, et presque tout ce qui reste tombe quand le jeu est muet. *Reste :* une coupure d’environ 0,1 seconde au départ d’une course de Crazy Taxi, et une écoute au haut-parleur de la console.
- 📝 **Mesurer les consoles 3D.** Essayer les consoles 3D de la fin des années 90, et ne garder que les jeux qui tournent bien.

</details>

<details open>
<summary><b>Image, son et confort</b> · ✅ 6 · 🔨 2 · 📝 1</summary>

- ✅ **Des profils d’image.** Grille d’écran, couleurs, lumière du soir et cadre, pour une console ou pour un seul jeu.
- ✅ **Vieux téléviseur et pixels transparents.** Deux nouveaux rendus d’image, à choisir en pause, avec trois forces.
- ✅ **Tes thèmes et tes cadres.** Déposer tes couleurs et tes cadres depuis la page web.
- ✅ **Choisir l’ambiance.** Couleurs, bruits de cartouche et musique d’étagère, chacun avec son volume.
- ✅ **Un aperçu avant de jouer.** Une courte vidéo ou quelques images dans la fiche du jeu.
- ✅ **Écouter ta musique.** Un lecteur de musique en cassettes pixel : les morceaux de ta carte, même capot fermé.
- 🔨 **Plus facile à lire.** Gros caractères, contraste renforcé et animations réduites.<br>*Déjà là :* texte agrandi, contraste renforcé et animations réduites, sur tous les écrans repérés. *Reste :* essayer sur un écran carré.
- 🔨 **Un écran de veille « télé ».** Au repos, l’étagère devient une petite télé muette, sans vider la batterie.<br>*Déjà là :* la petite télé, éteinte par défaut dans les réglages. *Reste :* mesurer la batterie sur console.
- 📝 **Floppy dans d’autres langues.** En plus du français et de l’anglais, selon les demandes.

</details>

<details open>
<summary><b>Jouer à plusieurs</b> · ✅ 2 · 🔨 4 · 📝 1</summary>

- ✅ **Des parties liées protégées.** La sauvegarde de chaque joueur est copiée et vérifiée. Si le lien se coupe, Floppy le dit.
- ✅ **Ton téléphone comme manette.** Le joueur 2 joue depuis son navigateur, sans rien installer.
- 🔨 **Plusieurs manettes.** Brancher des manettes et choisir qui est le joueur 1. La NES d’abord.<br>*Déjà là :* brancher une manette et choisir qui est le joueur 1. *Reste :* un essai avec de vraies manettes.
- 🔨 **Jouer à deux, chacun sa console.** Sur NES, Super Nintendo et Neo Geo.<br>*Déjà là :* la partie à deux, par le même lien que la Game Boy. *Reste :* un essai avec un vrai jeu, sur deux consoles.
- 🔨 **Jouer avec un ordinateur.** Une partie GBA entre Floppy et RetroArch, sur le même Wi-Fi.<br>*Déjà là :* Floppy rejoint une partie ouverte par RetroArch, ou ouvre la sienne. *Reste :* un essai avec un vrai RetroArch.
- 📝 **Relier deux consoles par câble.** En USB-C, si le modèle le permet. Le Wi-Fi reste possible.
- 🔨 **Inviter un ami à distance.** Une partie GBA avec un ami qui n’est pas chez toi.<br>*Déjà là :* Floppy rejoint l’adresse privée de ton ami, écrite dans un fichier de la carte ; il faut un réseau privé entre vos deux maisons. *Reste :* un essai avec un vrai ami à distance.

</details>

<details open>
<summary><b>La console et ses accessoires</b> · ✅ 3 · 🔨 8 · 📝 1</summary>

- ✅ **Un rapport pour demander de l’aide.** Il se télécharge depuis la page web, sans mot de passe ni nom de compte.
- ✅ **Une veille qui se rattrape.** Si la veille se bloque, l’écran, le son et le Wi-Fi reviennent tout seuls.
- ✅ **Un mode enfant plus précis.** Le parent coche les jeux autorisés un par un, et les réglages sont protégés.
- 🔨 **Un premier démarrage plus simple.** Langue, heure, Wi-Fi et ajout de jeux, étape par étape.<br>*Déjà là :* le Wi-Fi et l’ajout de jeux sont proposés après l’heure. *Reste :* l’essai complet sur console.
- 🔨 **Démarrage et batterie.** Mesurer les deux, puis allumer plus vite et tenir plus longtemps.<br>*Déjà là :* le démarrage est mesuré : 3,6 secondes du noyau à l’étagère. *Reste :* mesurer la batterie, console débranchée, puis améliorer.
- 🔨 **Un casque Bluetooth.** Le connecter, le retrouver, et revenir au haut-parleur quand il s’éteint.<br>*Déjà là :* trouver un casque, l’appairer, le retrouver et revenir au haut-parleur. *Reste :* l’essayer avec un vrai casque.
- 🔨 **Boutons et vibrations par jeu.** Choisir les boutons et les vibrations pour un jeu ou pour toute une console.<br>*Déjà là :* les boutons et les vibrations par jeu ou par console, avec retour en un appui. *Reste :* sentir les vibrations, console en main.
- 🔨 **Jouer sur la télé.** Vérifier l’image, le son et les manettes, modèle par modèle.<br>*Déjà là :* l’image, le son et la manette sur la télé, pour la RG34XX SP. *Reste :* l’essayer sur une vraie télé, puis sur les autres modèles.
- 🔨 **Le mode télé à la prise.** Au branchement, le texte grossit et le son passe sur la télé. Au débranchement, tout revient.<br>*Déjà là :* le passage sur la télé au branchement, et le retour tout seul. *Reste :* l’essayer sur une vraie télé.
- 🔨 **Guide et carte sur le second écran.** Sur une console à deux écrans : le guide, la carte du jeu et un marque-page.<br>*Déjà là :* le guide, les cartes, les chapitres et un marque-page sur l’écran du bas. *Reste :* l’essayer sur une console à deux écrans.
- 🔨 **Essayer les versions de test.** Pour les curieux, avec un retour possible à la version stable.<br>*Déjà là :* un réglage propose les versions d’essai, et l’éteindre ramène à la version stable, tes réglages copiés avant. *Reste :* publier une première version d’essai.
- 📝 **Veille et reprise sûres.** Fermer le capot, rouvrir et reprendre, vérifié modèle par modèle.

</details>
<!-- roadmap:end -->

<a id="nouveautés"></a>

## En préparation

> [!IMPORTANT]
> **Rien de cette partie n’est dans la version 3.0.4 que tu télécharges.** Le code est public, sur la branche
> [console-build](https://github.com/Mikasway/floppy/tree/console-build), mais il n’est dans aucune version publiée.

### Trois décors et leurs écrans de démarrage

Castlevania, The Legend of Zelda et Mario ont chacun un fond d’étagère et un écran de démarrage
assorti avec le logo officiel. Les trois décors sont installés et vérifiés sur la RG34XX SP de test.
Quand la série est cochée dans [Collections automatiques](#collections-automatiques), son étagère
prend ce fond toute seule.

Les trois écrans de démarrage :

<table>
<tr><td width="33%" align="center" valign="top"><img src=".github/resources/pixel/boot-castlevania.png" alt="Logo Floppy devant une abbaye sous la lune" width="240"><br>Castlevania</td><td width="33%" align="center" valign="top"><img src=".github/resources/pixel/boot-zelda.png" alt="Logo Floppy au milieu d’une forêt et de ruines moussues" width="240"><br>The Legend of Zelda</td><td width="33%" align="center" valign="top"><img src=".github/resources/pixel/boot-mario.png" alt="Logo Floppy au-dessus d’un pont et de collines en pixel art" width="240"><br>Mario</td></tr>
</table>

### Collections automatiques

Une étagère par série, dans l’ordre de sortie, et une étagère pour tes jeux terminés.

<details>
<summary><b>Comment ça marche</b></summary>

*Réglages > Étagère > Collections automatiques*

Coche ce que tu veux voir sur le mur : **Terminés**, pour tes jeux finis, et chaque série dont tu as
au moins deux jeux (*The Legend of Zelda*, *Final Fantasy*…). Floppy reconnaît la série d’après le
nom du fichier et range ses jeux par date de sortie. En haut de l’étagère, un cadre affiche le nom de
la série, avec un emblème pour les plus connues.

Les étagères cochées suivent les Favoris : depuis ceux-ci, **L2 / R2** passent de l’une à l’autre. Une image
`Wallpapers/Collections/<nom>.png` sert de fond à l’étagère du même nom.

Les collections faites à la main reviennent : un fichier texte par collection dans `Collections/`,
avec son étagère juste après les Favoris. Celles de la version 3.0.4 reparaissent telles quelles.
Seule l’ancienne collection des jeux terminés reste de côté : l’étagère **Terminés** la remplace,
cochée d’office si tu avais déjà des jeux terminés.

</details>

### Masquer des jeux ou une étagère

Range ce que tu ne veux plus voir, sans rien effacer de la carte.

<details>
<summary><b>Les touches</b></summary>

*SELECT maintenu*

Maintiens **SELECT** sur l’étagère d’une console ou dans les Favoris : le jeu devant toi est coché.
Coche ou décoche les autres avec **A** (*CHOIX* / *ÔTER*), puis appuie sur **SELECT** (*VISIBLE*).

| Touche | Action |
|---|---|
| **X** | masquer les jeux cochés. Les ROMs et les sauvegardes restent sur la carte |
| **Y** | les montrer à nouveau |
| **START** | masquer l’étagère de la console ouverte, ou la montrer à nouveau |
| **B** | quitter (*FIN*) |

</details>

### Des sauvegardes mieux protégées

L’ancienne sauvegarde est copiée avant d’être remplacée, et la nouvelle attend à l’abri quand la carte refuse
d’écrire.

<details>
<summary><b>Les quatre protections</b></summary>

- **Une copie d’abord.** Avant qu’un envoi depuis la page web, une synchro ou le chargement d’un vieil
  état ne remplace une sauvegarde, l’ancienne est gardée dans `Backups/`. Pour un jeu Game
  Boy, Game Boy Color ou GBA, sa fiche sur la page web montre ces copies, et *Rendre cette copie*
  remet celle que tu choisis. Sur la console, *Réglages > Système > Copies gardées*
  remet une copie pour toutes les consoles, PSP, jeux PC et Neo Geo compris.
- **Une carte qui refuse d’écrire.** La sauvegarde attend dans un abri, hors du volume des jeux, et
  revient dès que la carte l’accepte, même après une extinction. L’alarme nomme le fichier et la
  cause (*carte pleine*, par exemple), ou dit *ne pas éteindre* si l’abri n’a pas pu la prendre.
- **Un état chargé par erreur.** L’instant d’avant reste sur la carte jusqu’au prochain
  chargement. Il est dans *Menu en jeu > États*, sous le titre *Avant chargement*. PPSSPP garde ses propres états.
- **Une partie liée.** La sauvegarde est copiée dans `Backups/link/` au début, puis vérifiée toutes les
  5 secondes. Si le lien se coupe, Floppy le dit. *Votre sauvegarde est intacte* ne s’affiche
  qu’après relecture de la carte.

</details>

### Un accès web plus sûr

Gamebit, la page web de la console, est déjà dans la 3.0.4. Les améliorations ci-dessous n’y sont pas.

<details>
<summary><b>Envois, copies, PIN et diagnostic</b></summary>

- La page passe en français si ton navigateur l’est.
- Un envoi de jeux coupé reprend là où il s’était arrêté, tant que Gamebit reste ouvert.
- L’espace libre est affiché, et un envoi trop gros est refusé avant de commencer.
- Un refus dit pourquoi : carte pleine, fichier trop gros, jeu ouvert sur la console…
- Après 5 PIN faux, l’appareil est bloqué. Rouvre Gamebit pour avoir un nouveau PIN.
- *Outils > Diagnostic* télécharge un rapport à relire, puis à joindre si tu demandes de l’aide. Il cite des noms de
  jeux, jamais un mot de passe, un nom de compte ou un nom de réseau Wi-Fi.

</details>

### Le sac de déménagement

Tu changes de carte ou de console ? Tes sauvegardes, tes listes et tes réglages tiennent dans un seul fichier.

<details>
<summary><b>Ce qu’il contient, et comment s’en servir</b></summary>

Sur la page Gamebit, *Outils > Sac de déménagement*

*Sortir le sac* télécharge un fichier avec tes sauvegardes, tes favoris, tes jeux terminés, ton historique et
tes réglages. Sur l’autre carte, *Rentrer un sac* montre d’abord ce qui va changer, et attend ton accord. Une
sauvegarde sur le point d’être remplacée est copiée d’abord, et tes favoris et jeux terminés s’ajoutent à ceux
qui sont déjà là.

Les jeux se copient à part. Les états, le Wi-Fi, les comptes et les succès RetroAchievements ne sont pas dans
le sac.

</details>

### Des jeux envoyés depuis RomM

Si tu gardes tes jeux sur ton propre serveur RomM, envoie-les à la console en Wi-Fi : ils arrivent sur
l’étagère.

<details>
<summary><b>L’association, et ce qu’il faut</b></summary>

*Réglages > Outils > RomM*

Entre l’adresse de ton serveur, puis choisis *Associer*. Il faut RomM 5.4 ou plus récent. Ça marche pour les dix
consoles de la 3.0.4 et pour la Neo Geo, avec un seul fichier par jeu pour l’instant : un jeu PlayStation fait
d’un `.cue` ou d’un `.m3u` se copie encore à la main. Floppy vérifie qu’il y a assez de place sur la carte.

</details>

### RetroAchievements

Gagne des succès dans tes jeux en cartouche.

<details>
<summary><b>La connexion, et les consoles concernées</b></summary>

*Réglages > Outils > RetroAchievements*

Connecte ton compte RetroAchievements sur la console et active le Wi-Fi. Les succès s’affichent pendant que tu
joues, et *Succès*, dans le menu en jeu, donne la liste de ceux du jeu. Ça marche sur Game Boy, Game Boy Color,
GBA, NES, Super Nintendo, Mega Drive, Master System, Game Gear et Neo Geo, pas sur PlayStation ni PSP.

</details>

### Des écrans plus clairs

Une barre identique partout, et des messages qui disent quoi faire.

<details>
<summary><b>Légendes, étagère vide, fichiers manquants, trophées</b></summary>

- La barre de slot devient la même partout, à la place d’une façade par console, avec des légendes courtes (*FIN*, *CHOIX*, *ÔTER*…) et plus
  aucun texte hors de l’écran, avec ou sans le mode pixel.
- Une étagère vide dit quoi faire : où copier des jeux, ou comment réafficher ceux qui sont masqués.
- Un jeu qui ne peut pas démarrer dit quel fichier manque et dans quel dossier le mettre : un BIOS, le
  fichier d’un `.cue` ou le premier disque d’un `.m3u`.
- Avec un compte RetroAchievements (*Réglages > Outils*), un compteur de trophées affiche en haut à
  droite de l’étagère les succès du jeu sélectionné.
- En mode pixel, les boutons, les messages, les icônes et les titres sont tous dessinés en pixel art, sans rien
  de lissé. Dans un menu, la ligne choisie passe en or, le même que celui de la coche des jeux terminés.
- À 10 % de batterie ou moins, une petite batterie rouge clignote dans le coin du jeu.

</details>

### Menu PSP Floppy

Si tu l’actives, un panneau de Floppy prend la place du menu de PPSSPP sur la touche **MENU**. Dans la 3.0.4,
**MENU** ouvre toujours le menu de PPSSPP.

<details>
<summary><b>Voir le prototype</b></summary>

Le prototype sur PPSSPP 1.20.4 autonome a été testé sur RG34XX SP. **MENU** ouvre le panneau
Floppy, **Reprendre** rend la main au jeu et **Éjecter** revient à l’UMD sélectionné. On peut aussi y
sauvegarder ou charger un état et ouvrir le menu complet de PPSSPP. Ce menu reste en option. Pour
l’essayer, crée un fichier vide `Config/psp-pause-menu` sur la carte.

<p align="center"><img src=".github/resources/pixel/psp-menu.png" alt="Menu PSP Floppy sur RG34XX SP, avec Reprendre et Éjecter" width="360"></p>

L’image montre le premier essai, avec deux boutons.

</details>

### Neo Geo

Une onzième console, avec sa propre cartouche.

<details>
<summary><b>Jeux, BIOS et émulateurs</b></summary>

Place les jeux dans `Games/NEOGEO/`. Floppy choisit le cœur selon le format.

- **FinalBurn Neo** pour les romsets `.zip`. Garde le nom d’origine du fichier (par exemple `mslug.zip`) et utilise
  un romset compatible avec ta version du cœur. Place le BIOS `neogeo.zip` dans `BIOS/fbneo/`, sauf si ton romset
  inclut déjà le BIOS. Installe un cœur Linux ARM64 compatible avec ton BaseOS dans `Cores/fbneo_libretro.so`
  à la racine de Floppy. Le dossier `Cores/` est conservé lors des mises à jour.
  [Documentation FinalBurn Neo](https://docs.libretro.com/library/fbneo/) · [Builds Linux ARM64 publiés par Libretro](https://buildbot.libretro.com/nightly/linux/aarch64/latest/)
- **Geolith** pour les cartouches `.neo`. Place `aes.zip` ou `neogeo.zip` dans `BIOS/`.
  Floppy privilégie l’AES si les deux BIOS sont présents. En MVS, **SELECT** ajoute un crédit.
  Si une cartouche et un romset ont le même nom, Floppy conserve l’entrée `.neo`. Renomme la cartouche pour afficher les deux.
  [Documentation Geolith](https://docs.libretro.com/library/geolith/)
- **BIOS, région et cheats.** *Réglages > Jeu* permet de choisir le BIOS Neo Geo (AES, MVS ou Universe BIOS, s’il
  est sur ta carte) et la région. *Récupérer les images* télécharge aussi les cheats des jeux FinalBurn Neo.

</details>

### Un premier jeu PC

Les jeux PC portés sur la console ont leur étagère, **PortMaster**. Pour l’instant, elle connaît un seul jeu :
Blobby Volley 2.

<details>
<summary><b>À quoi ça ressemble, et ce qu’il faut</b></summary>

Le jeu est rangé sur l’étagère dans un boîtier CD. Quand tu le lances, le boîtier s’ouvre et le disque glisse
dans la fente ; quand tu le quittes, tu reviens à l’étagère. Les touches de volume marchent pendant la partie,
et les réglages du jeu sont gardés.

Il faut BaseOS 1.6.0 ou plus récent. Les fichiers du jeu ne sont pas fournis avec Floppy : ils vont dans
`Games/PORTS/`.

</details>

### Et aussi

- **Un seul jeu suffit.** Avec un seul jeu sur la carte, Floppy s’ouvre sur l’étagère, avec le Wi-Fi et les
  Réglages à portée de main, et **A** lance le jeu.
- **Jeux compressés.** Les jeux Game Boy, Game Boy Color, GBA, NES, Super Nintendo, Mega Drive, Master System et
  Game Gear peuvent rester dans leur `.zip`.
- **Un écran par jeu.** *Réglages > Écran > Écran de ce jeu* garde un filtre pour ce jeu seulement, et sa propre
  taille d’image sur la plupart des consoles.
- **Des boutons plus réactifs.** *Réglages > Jeu > Images préemptives* fait réagir un jeu en cartouche une ou
  deux images plus tôt. C’est désactivé au départ.
- **Étiquettes.** Floppy cherche d’abord de vraies étiquettes scannées dans sa propre collection, et les jeux
  Neo Geo ont aussi la leur.
- **Synchro.** Si une console n’arrive pas à lire ses favoris ou ses jeux terminés, la synchro laisse cette liste
  de côté au lieu de la vider sur l’autre. Une synchro coupée en route n’est plus annoncée comme réussie.
- **Favoris et jeux terminés.** Une ligne abîmée dans le fichier ne vide plus toute la liste.
- **Mises à jour.** Après trois démarrages ratés d’une nouvelle version, la précédente revient toute seule.
  Cette protection commence à la mise à jour qui suit celle qui l’apporte.
- **NES.** Nestopia devient l’émulateur par défaut, et l’émulateur se choisit par jeu avec START. Un jeu qui a
  déjà des états sauvegardés sous FCEUmm y reste.
- **PlayStation.** Un jeu en plusieurs disques s’affiche une seule fois, sous le nom de son `.m3u` placé dans
  le même dossier que les disques.
- **PSP.** PPSSPP 1.20.4 autonome, compilé pour Floppy, remplace celui d’Anbernic. Sur l’étagère, le disque remplit sa
  coque UMD et garde sa taille entière quand tu l’insères, comme les disques PS1.
- **PSP dans ta langue.** PPSSPP et le panneau PSP de Floppy suivent la langue choisie dans Floppy, français
  ou anglais.
- **Deux sauvegardes pour un jeu.** S’il a été joué sur deux consoles, Floppy demande laquelle jouer et garde l’autre.
- **Copies gardées.** *Réglages > Système > Copies gardées* remet une ancienne sauvegarde d’un jeu, depuis la console. Pour la PSP, les jeux PC et la Neo Geo, tous les fichiers d’une sauvegarde reviennent ensemble (sauf un jeu PSP en `.chd`).
- **Recherche.** La première ligne des Réglages trouve un jeu par son titre, sur toutes les consoles.
- **Un jeu au hasard.** Maintiens **B** sur l’étagère : elle glisse jusqu’à un jeu, et **A** le lance.
- **Tri.** *Réglages > Étagère > Trier par* met devant les jeux joués en dernier, le plus longtemps, ou arrivés en dernier sur la carte.
- **Vérifier les jeux.** *Réglages > Système > Vérifier les jeux* liste les fichiers qui manquent, vides ou abîmés, et
  dit où les remettre.
- **Notes.** Écris des notes sur un jeu depuis le menu en jeu (*Plus > Notes*) ou depuis *Réglages > Système > Notes*.
- **Livret.** Mets les pages du livret d’un jeu en images dans `Guides/<console>/<jeu>/` : tu le lis page par page, avec un zoom, en jeu (*Plus > Livret*) ou depuis *Réglages > Système > Livret*, et il se rouvre à la page laissée.
- **Traductions et versions modifiées.** Un fichier `.bps`, `.ups` ou `.ips` ajoute une deuxième cartouche à côté de
  l’original, qui n’est jamais modifié. Ça marche sur les consoles à cartouche, sauf la Neo Geo. La version traduite a ses propres succès RetroAchievements, quand le service la connaît.
- **Menu en jeu.** Les cinq mêmes lignes sur toutes les consoles, sauf la PSP et les jeux PC : Reprendre, Sauvegarder,
  Charger, Plus et Éjecter.
- **RomM.** La sauvegarde d’un jeu part sur ton serveur après la partie et revient sur tes autres consoles. Un
  téléchargement coupé reprend là où il s’était arrêté. Ça marche aussi pour les disquettes Famicom, les jeux Neo Geo (`.zip` et `.neo`) et la PSP. L’endroit où tu as quitté un jeu voyage avec sa sauvegarde, entre consoles qui ont le même émulateur.

## Merci

> **Merci à [@RetroGameCorps](https://www.youtube.com/@RetroGameCorps) et
> [@TechDweeb](https://www.youtube.com/@TechDweeb).** Vos vidéos m’ont donné envie de me lancer
> dans le rétrogaming. Floppy porte un clin d’œil à chacun de vous avec deux fonds en pixel art,
> le tapis de découpe vert de Retro Game Corps et le bureau en bois de TechDweeb.
>
> *If you ever give Floppy a try on one of your handhelds, I’d love to hear what you think.*

Merci à [slot.](https://github.com/slot-cfw/slot) pour l’idée de départ : Floppy a été créé à partir de là.

## Sources et crédits

Floppy est créé par **[Mikasway](https://github.com/Mikasway)**, avec l’assistance de l’IA : le pixel art, les
nouvelles consoles, les menus et la synchronisation. Il s’appuie aussi sur le travail de beaucoup de monde :

- **[slot.](https://github.com/slot-cfw/slot)** (Brandon Kowalski, slot-cfw) : merci pour le point
  de départ, l’art de [Markus](https://github.com/MarkusMaribu) et **BaseOS**, le système sur lequel
  Floppy tourne.
- **[slot. for Android](https://github.com/Baggio94/slot-for-android)** (Baggio94) : les moules des
  cartouches NES / Famicom, Super Nintendo, Mega Drive, Master System et Game Gear, dessinés par
  Siham d’après les captures *support-2D* de [ScreenScraper](https://www.screenscraper.fr), et le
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
  (cbepx-me) : la référence qui a montré comment l’OS Anbernic lance son PPSSPP.
- **L’OS d’origine Anbernic** : le PPSSPP autonome, sa SDL avec le pilote « mali » et sa
  configuration. Le pilote GPU Mali, propriétaire, n’est pas publié ici.
- Émulateurs : [mGBA](https://github.com/mgba-emu/mgba), [gpSP](https://github.com/libretro/gpsp),
  [Gambatte](https://github.com/libretro/gambatte-libretro),
  [FCEUmm](https://github.com/libretro/libretro-fceumm),
  [Nestopia UE](https://github.com/libretro/nestopia) (en préparation), [Snes9x](https://github.com/libretro/snes9x),
  [Snes9x 2005](https://github.com/libretro/snes9x2005) (compilé pour le H700),
  [Genesis Plus GX](https://github.com/libretro/Genesis-Plus-GX) (Eke-Eke, Charles MacDonald ;
  compilé pour le H700, licence non commerciale),
  [PCSX ReARMed](https://github.com/libretro/pcsx_rearmed),
  [PPSSPP](https://github.com/hrydgard/ppsspp) v1.20.4 (compilé pour le H700, avec le correctif de
  `cores/ppsspp`).
- **[Nodosumi](https://github.com/cloudwithax/nodosumi)** (cloudwithax) : cœur libretro retenu pour le futur support Dreamcast sur H700.
- Images : la [LaunchBox Games Database](https://gamesdb.launchbox-app.com) (photos de cartouches,
  de disques et d’UMD) et [libretro-thumbnails](https://github.com/libretro-thumbnails/libretro-thumbnails)
  (jaquettes et écrans titres). Les photos sont téléchargées par la console et restent la propriété
  de leurs auteurs. Les étiquettes visibles sur les images d’étagère de cette page viennent de
  [ScreenScraper](https://www.screenscraper.fr), sous licence
  [CC BY-NC-SA 4.0](https://creativecommons.org/licenses/by-nc-sa/4.0/).
- Filtres : lcd1x de jdgleaver (d’après lcd3x de Gigaherz) et psp_color de hunterk et Pokefan531.
- Police du mode pixel : [Jersey 10](https://github.com/scfried/soft-type-jersey) (The Soft Type
  Project, licence SIL OFL 1.1), avec son em ajusté pour tomber sur la grille de pixels ; renommée
  « Floppy Pixel » comme le demande la licence.
- Fonds d’écran et écrans de démarrage pixel art : illustrations originales pour Floppy,
  générées avec ImageGen et adaptées à la définition de l’écran.

Le détail des licences est dans `System/licenses/` de chaque release. Floppy est un projet
indépendant, sans lien avec les auteurs de slot. ni avec Anbernic.

## Développement

<details>
<summary><b>Construire et publier</b></summary>

- Construire et publier une release : `tools/make-release.sh VERSION [BASE]` produit le zip et
  `versions.json` ; une branche `release-vVERSION` qui les contient est publiée par le workflow
  *Publish release*, puis supprimée. Avant la première publication, indique en deuxième argument le dossier ou le ZIP de base local. Ajoute aussi `release-notes.md` à la branche de publication.
- Refaire les listes de photos d’étiquettes : pousser une branche `cart-labels-*` ; le workflow
  *Cart label lists* lance `tools/make-cart-labels.py` et y ajoute les listes et des photos
  d’exemple pour vérifier les découpes.
- Le cœur PPSSPP libretro se construit avec `cores/ppsspp/build.sh`.
- Voir `tools/pixel-art/README.md` pour les formats des fonds d’écran et des logos.

</details>
