<p align="center"><img src=".github/resources/floppy-hero.png" alt="Les cartouches, disques et UMD de Floppy : Game Boy, GBA, NES, Famicom, Super Nintendo, Mega Drive, Master System, Game Gear, PlayStation et PSP" width="100%"></p>

<h1 align="center">Floppy</h1>

<p align="center">
<b>Onze consoles sur une étagère de cartouches, et toutes tes consoles synchronisées.</b><br>
Pour les Anbernic H700 : RG34XXSP, RG35XXH, RG35XXSP…
</p>

<p align="center">
<img src="https://img.shields.io/badge/H700-RG34XXSP%20·%20RG35XXH%20·%20RG35XXSP-555?style=for-the-badge" alt="Consoles">
<img src="https://img.shields.io/badge/RG%20DS%2B-Nintendo%20DS-555?style=for-the-badge" alt="Nintendo DS">
<a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--3.0-c0392b?style=for-the-badge" alt="GPL-3.0"></a>
</p>

<p align="center">
<a href="https://github.com/Mikasway/floppy/releases/download/v3.0.4/floppy-v3.0.4-h700.zip"><b>⬇ Télécharger Floppy 3.0.4</b></a> ·
<a href="#-nouveau--la-synchro-entre-consoles"><b>Synchro</b></a> ·
<a href="#installation"><b>Installer</b></a> ·
<a href="#consoles"><b>Consoles</b></a> ·
<a href="#sources-et-crédits"><b>Crédits</b></a>
</p>

---

Dans Floppy, chaque jeu est une **cartouche sur une étagère** : on la choisit, on l'insère, on
joue. **Game Boy, Game Boy Color, GBA, NES, Super Nintendo, Mega Drive, Master System, Game Gear,
PlayStation et PSP**, chacune avec sa vraie cartouche, son vrai disque ou son vrai UMD, et
maintenant **la synchro entre toutes tes consoles**.

> **Merci à [@RetroGameCorps](https://www.youtube.com/@RetroGameCorps) et
> [@TechDweeb](https://www.youtube.com/@TechDweeb).** Vos vidéos m’ont donné envie de me lancer
> dans le rétrogaming. Floppy porte un clin d’œil à chacun de vous avec deux fonds en pixel art,
> le tapis de découpe vert de Retro Game Corps et le bureau en bois de TechDweeb.
>
> *If you ever give Floppy a try on one of your handhelds, I’d love to hear what you think.*

Merci à [slot.](https://github.com/slot-cfw/slot) pour l'idée de départ : on a créé Floppy à partir
de là, avec toutes les nouveautés ci-dessous.

> [!TIP]
> **[Télécharger Floppy 3.0.4 pour H700](https://github.com/Mikasway/floppy/releases/download/v3.0.4/floppy-v3.0.4-h700.zip)**
> BaseOS est requis. Suis le [guide d’installation](#installation) pour préparer ta carte SD.

## 🔗 Nouveau : la synchro entre consoles

*Réglages > Outils > Synchro*

Les consoles Anbernic à puce H700 sont partout, et beaucoup de joueurs en ont plusieurs, une dans le salon, une dans le sac, celle des enfants. **Floppy les
relie** : tu commences une partie sur l'une, tu la continues sur l'autre, sans câble, sans carte SD
à recopier, sans compte ni cloud. Tes données de jeu restent sur ton Wi-Fi.

**Une seule fois, pour lier deux consoles** (sur le même Wi-Fi) :

1. Sur la première : *Lier une console*. Un code à 4 chiffres s'affiche.
2. Sur l'autre : *Entrer un code*, et taper ce code.

Pour une troisième, recommencer depuis n'importe laquelle des deux. Ensuite **elles se
synchronisent toutes seules** dès qu'elles se retrouvent sur le même Wi-Fi : juste après chaque
partie, toutes les 10 minutes, ou tout de suite avec *Synchroniser*.

| Ce qui se synchronise | Comment |
|---|---|
| 💾 **Sauvegardes** | Changée sur une console, elle passe sur l'autre. Changée sur les deux, la plus récente gagne et l'autre est gardée dans `Backups/sync/`, qui garde les 10 dernières copies et la première de chaque jour sur 10 jours. |
| ⭐ **Favoris** et ✔️ **jeux terminés** | Ce qui est ajouté ou retiré d'un côté l'est aussi de l'autre. |
| 🔄 **Mises à jour de Floppy** | Les consoles se signalent les versions plus récentes sur le Wi-Fi. Le téléchargement de la mise à jour passe par GitHub et nécessite Internet. |

Pour la PSP, seul le dossier `Saves/PSP/SAVEDATA/` voyage entre les consoles. Les commandes,
les filtres et les états instantanés de PPSSPP restent propres à chaque appareil.

Rien ne bouge pendant qu'un jeu tourne, une sauvegarde supprimée n'est jamais supprimée sur l'autre
console, et seules les consoles liées avec le code se reconnaissent : le secret partagé ne passe
jamais en clair sur le réseau. *Délier cette console* la sort du groupe sans rien effacer.

## Fonds d’écran et écrans de démarrage

### 🌆 Fonds d'écran pixel art

*Réglages > Étagère > Fond d'écran*

<table>
<tr><td align="center"><img src="card/System/Wallpapers/Floppy.png" alt="Floppy" width="200"><br>Floppy</td><td align="center"><img src="card/System/Wallpapers/Cosmos.png" alt="Cosmos" width="200"><br>Cosmos</td><td align="center"><img src="card/System/Wallpapers/Cr%C3%A9puscule.png" alt="Crépuscule" width="200"><br>Crépuscule</td></tr>
<tr><td align="center"><img src="card/System/Wallpapers/D%C3%A9sert.png" alt="Désert" width="200"><br>Désert</td><td align="center"><img src="card/System/Wallpapers/For%C3%AAt.png" alt="Forêt" width="200"><br>Forêt</td><td align="center"><img src="card/System/Wallpapers/Montagnes.png" alt="Montagnes" width="200"><br>Montagnes</td></tr>
<tr><td align="center"><img src="card/System/Wallpapers/Ville%20la%20nuit.png" alt="Ville la nuit" width="200"><br>Ville la nuit</td><td align="center"><img src="card/System/Wallpapers/TechDweeb.png" alt="TechDweeb" width="200"><br>TechDweeb</td><td align="center"><img src="card/System/Wallpapers/Retro%20Game%20Corps.png" alt="Retro Game Corps" width="200"><br>Retro Game Corps</td></tr>
</table>

Les sept décors pixel art d’origine reviennent, de **Cosmos** à **Ville la nuit**.
**TechDweeb** et **Retro Game Corps** complètent la collection,
avec un cadrage dédié en 720 × 480, 640 × 480 et 720 × 720. Une carte neuve s’ouvre sur **Floppy**.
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

Le choix est écrit sur la partition de démarrage dès qu'on le change et s'affiche au prochain
allumage. Pour ajouter les siens, poser un `.bmp` 24 bits dans un dossier `Bootscreens/` à la racine
de la carte (pas dans `System/`, qu'une mise à jour remplace) : il est agrandi par pixels entiers
jusqu'à remplir l'écran, puis recadré au centre (un dessin en 240 × 160 reste net).
Un `Config/bootlogo.bmp` reste prioritaire sur ce réglage.

## Sur l'étagère, pareil pour toutes les consoles

| Touche | Action |
|---|---|
| **START** | choisir l'émulateur du jeu : la cartouche s'ouvre sur sa carte, Gauche / Droite déplace la puce, A garde le choix pour ce jeu |
| **SELECT** | le Studio : changer l'étiquette du jeu (vraie étiquette découpée dans une photo, jaquette, ou titre écrit à la main) |
| **X maintenu** | donner un statut au jeu : **À essayer**, **En cours**, **En pause** ou **Terminé**. **A** valide, **B** referme. Un ✔ jaune s'affiche sur les jeux terminés ; *Aucun* enlève le statut |
| **Y** | favori |

Sur Super Nintendo, START propose Snes9x 2005 Plus (rapide) ou Snes9x (précis), comme mGBA / gpSP
sur GBA. Les consoles qui n'ont qu'un émulateur montrent leur puce seule. Chaque console a sa
carte : le circuit de la cartouche NES, SNES, Mega Drive, Master System ou Game Gear (avec les
contacts de son port), la carte mère de la PlayStation ou de la PSP pour un disque ou un UMD.
Comme sur GBA, la carte reste posée dans son support : le dos de la coque de la cartouche, à sa
couleur, ou le boîtier ouvert de la console (la PS1 grise et ses ports, la PSP et sa forme ovale).

Le *Statut* est aussi dans le menu en jeu (**Plus**). Seul *Terminé* passe d'une console à l'autre
avec la synchro. Le nom de chaque console, en arrivant sur son étagère,
dit où tu en es : *SUPER NINTENDO · 3/36 TERMINÉS*.

### Tes collections

Maintiens **Y** sur un jeu pour le ranger dans une collection, ou en créer une. Les Favoris et tes
collections sont au même endroit, l'étagère **Collections** : **A** en ouvre une, **B** revient au mur,
**START** la renomme, la supprime ou change sa couverture, **L2 / R2** passent de l'une à l'autre.
*Mode étagère → Collections* masque les consoles. Dans une collection, **SELECT** maintenu prend le jeu de devant : gauche et
droite le déplacent, A le pose. Dans la liste (**Y** maintenu), START renomme, supprime ou choisit la
couverture. Une image `Wallpapers/Collections/<nom>.png` sert de fond à l'étagère du même nom.

Les collections automatiques (une étagère par série ou par statut) n'existent plus : le statut d'un
jeu se donne et se lit avec **X maintenu**. Rien n'est effacé sur ta carte : tes statuts restent,
`Config/series.txt` et l'ancienne collection des jeux terminés aussi, simplement plus affichés. Si
l'étagère unique du mode enfant en était une, elle est vide et le mode enfant reste verrouillé : un
parent le déverrouille (START + SELECT + L2 + R2 à l'ouverture) et choisit une autre étagère.

### Masquer des jeux et des étagères

Maintiens **SELECT** pour ouvrir la sélection multiple, coche ou décoche les jeux avec **A**, puis
appuie sur **SELECT** pour passer en **Visibilité**.

| Touche en Visibilité | Action |
|---|---|
| **X** | masquer les jeux cochés, sur toutes les étagères. Les ROMs et les sauvegardes restent sur la carte |
| **Y** | montrer à nouveau les jeux cochés |
| **START** | masquer l'étagère de la console ouverte, ou la montrer à nouveau |
| **B** / **SELECT** | quitter |

## Points forts

- 🔗 **Toutes tes consoles synchronisées** : sauvegardes, favoris, jeux terminés et
  mises à jour, sur ton Wi-Fi, sans compte. Voir [la synchro](#-nouveau--la-synchro-entre-consoles).
- 🎮 **Dix consoles, une seule étagère.** Game Boy, GBC, GBA, NES, SNES, Mega Drive, Master System,
  Game Gear, PS1 et PSP, avec les bons émulateurs déjà installés.
- 🧩 **De vraies cartouches.** Chaque jeu prend la forme et la couleur de sa cartouche d'origine,
  d'après sa région et son éditeur : NES ou Famicom (Namco, Konami…), SNES US ou Super Famicom,
  Mega Drive européenne, japonaise, EA, Accolade, Codemasters, Virtua Racing, Sonic & Knuckles,
  Master System ou Mark III… et Zelda en or.
- 🏷️ **De vraies étiquettes.** *Récupérer les images* découpe l'étiquette dans une photo de la vraie
  cartouche, la sérigraphie dans une photo du vrai disque PS1, et pose la photo du vrai UMD sur les
  jeux PSP. SELECT sur un jeu permet d'en choisir une autre.
- ✔️ **Jeux terminés** : X maintenu puis A pose un ✔ jaune sur les jeux finis et compte, console par
  console, combien tu en as fini.
- 📚 **Tes collections** : Y maintenu range un jeu dans une étagère à toi, toutes consoles mêlées ;
  L2 / R2 les feuillettent.
- 🪄 **Cheats** : les codes de la base libretro (Game Genie, Action Replay, GameShark…)
  arrivent avec les images, et se cochent dans le menu en jeu.
- 🔌 **Une carte par console** : START ouvre la cartouche (ou le disque) sur le circuit de sa
  console, de la NES à la carte mère de la PSP.
- 🚀 **La PSP à pleine vitesse.** Les jeux PSP passent par PPSSPP v1.20.4, compilé par Floppy, qui
  dessine avec le GPU de la console (pilote de BaseOS) et la SDL de l'OS Anbernic ; Floppy revient
  tout seul quand on quitte le jeu.
- ⚡ **Rapide.** Processeur à fond pendant les jeux console, Snes9x 2005 par défaut sur SNES, rendu
  PS1 sur un second cœur, avance rapide réelle.
- 🖼️ **Filtres d'image** : Net, Brut, Lisse, Lignes, CRT, LCD 1x et LCD PSP, plein écran ou format
  d'origine. LCD 1x et LCD PSP marchent sur toutes les consoles, Game Boy, GBA et PSP comprises.
- 🌙 **Profils d'image** : Portable, Salon, Vif ou Soir règlent d'un coup le filtre, les couleurs, la
  lumière du soir et le cadre, pour une console ou pour un seul jeu. Sans profil, rien ne change.
- 👾 **Pixel art** : police pixel partout, six fonds d'écran pixel art et quatre écrans de
  démarrage, ou le logo d'origine de la console.
- 🇫🇷 **En français**, ou en anglais au choix, jusque dans les menus de PPSSPP.
- 🔄 **Mises à jour depuis la console**, directement depuis ce dépôt.

## Installation

**BaseOS est requis.** Floppy 3.0.4 a été vérifié sur une RG34XX SP avec BaseOS 1.5.5.

1. Sur une carte neuve, sauvegarde d’abord son contenu, puis flashe la version de BaseOS prévue
   pour ton modèle sur la carte TF1. Le flash efface cette carte. [Télécharger BaseOS](https://github.com/pvaibhav/BaseOS/releases/latest) · [Guide officiel BaseOS](https://github.com/pvaibhav/BaseOS/wiki/BaseOS-Install-Guide)
2. Décompresse Floppy et copie **le contenu** du dossier `floppy-v3.0.4` à la racine du volume
   `BASEOS` sur TF1, ou de la carte TF2 dédiée à Floppy. Le dossier `System/` doit être à la racine.
   [Télécharger Floppy 3.0.4 pour H700](https://github.com/Mikasway/floppy/releases/download/v3.0.4/floppy-v3.0.4-h700.zip)
3. Place tes jeux dans `Games/<CONSOLE>` puis démarre la console. Sur une carte neuve, Floppy te
   demande la langue avant de régler l’heure.

Si BaseOS est déjà installé, passe directement à l’étape 2. Pour migrer d’une ancienne version
de slot ou de Floppy, sauvegarde ta carte et copie la mise à jour par-dessus l’installation existante.

Les versions suivantes s'installent depuis la console : *Réglages > Système > Mises à jour*.
Toute seule, quand elle est sur l'étagère avec le Wi-Fi, la console regarde s'il y a une nouvelle
version (peu après le démarrage, puis toutes les 6 heures) et la propose : A pour l'installer,
B pour plus tard. Toutes tes consoles restent ainsi sur la même version.
Tout le détail est dans `LISEZMOI.txt`, à la racine du zip.

## Consoles

| Console | Dossier | Émulateur | Sur l'étagère |
|---|---|---|---|
| **Game Boy / Color** | `GB` `GBC` | mGBA, Gambatte | cartouche Game Boy |
| **Game Boy Advance** | `GBA` | mGBA, gpSP | cartouche GBA |
| **NES / Famicom** | `NES` | Nestopia par défaut (`System/nestopia_libretro.so`), FCEUmm au choix par jeu | cartouche NES ou Famicom, avec sa vraie étiquette |
| **Super Nintendo** | `SNES` | Snes9x 2005 Plus (rapide) ou Snes9x (précis) | cartouche US ou Super Famicom / PAL |
| **Mega Drive / Genesis** | `MD` | Genesis Plus GX | cartouche de la région et de l'éditeur |
| **Master System** | `SMS` | Genesis Plus GX | cartouche Master System ou Mark III |
| **Game Gear** | `GG` | Genesis Plus GX | cartouche Game Gear |
| **PlayStation** | `PS1` | PCSX ReARMed | disque avec sa vraie sérigraphie |
| **Dreamcast** | `DC` | Nodosumi | disque avec sa vraie sérigraphie |
| **PSP** | `PSP` | PPSSPP v1.20.4 compilé par Floppy (GPU), cœur PPSSPP en secours | UMD |
| **Neo Geo AES / MVS** | `NEOGEO` | FinalBurn Neo (.zip), Geolith (.neo) | cartouche et façade Neo Geo |
| **Nintendo DS** | `NDS` | DSperate par défaut (`slot_ds.so`), melonDS au choix par jeu | carte DS |

- **Neo Geo** (pas encore dans une release : absente de la 3.0.4) : place les jeux dans `Games/NEOGEO/`. Floppy choisit le cœur selon le format.
  - **FinalBurn Neo** pour les romsets `.zip`. Garde le nom d’origine du fichier (par exemple `mslug.zip`) et utilise
    un romset compatible avec ta version du cœur. Place le BIOS `neogeo.zip` dans `BIOS/fbneo/`, sauf si ton romset
    inclut déjà le BIOS. Installe un cœur Linux ARM64 compatible avec ton Base OS dans `Cores/fbneo_libretro.so`
    à la racine de Floppy. Le dossier `Cores/` est conservé lors des mises à jour.
    [Documentation FinalBurn Neo](https://docs.libretro.com/library/fbneo/) · [Builds Linux ARM64 publiés par Libretro](https://buildbot.libretro.com/nightly/linux/aarch64/latest/)
  - **Geolith** pour les cartouches `.neo`, fourni dans le paquet H700. Place `aes.zip` ou `neogeo.zip` dans `BIOS/`.
    Floppy privilégie l’AES si les deux BIOS sont présents. En MVS, **SELECT** ajoute un crédit.
    Si une cartouche et un romset ont le même nom, Floppy conserve l’entrée `.neo`. Renomme la cartouche pour afficher les deux.
    [Documentation Geolith](https://docs.libretro.com/library/geolith/)
- **Nintendo DS** (pas encore dans une release : absente de la 3.0.4) : jeux en `.nds` dans `Games/NDS/`,
  sans BIOS à fournir. DSperate est le cœur par défaut ; melonDS est plus lent sur H700.
  Un jeu qui a déjà des états melonDS reste sur melonDS. Si le
  `.so` d'un des deux cœurs manque sur la carte, Floppy ouvre le jeu sur l'autre.
  Sur une console à un seul écran, les deux écrans du jeu s'affichent ensemble, l'un en grand et
  l'autre en petit ; **L2** les échange. Le menu en jeu > Plus > Commandes du jeu > *Disposition*
  propose *Écran du haut*, *Écran du bas* ou *Les deux (70 %)*, pour ce jeu ou pour tous les jeux DS.
  Avec un seul écran affiché, *Échelle* propose *Format d'origine* ou *Plein écran*, sans bandes noires.
  Avec un stick gauche, il déplace le stylet sur l'écran du bas et **R2** maintenu touche. L2 et R2 se
  changent sur la même page. Essayé sur RG34XX SP.
  Certains jeux au stylet se jouent aussi au stick, sur une console à deux sticks : le gauche déplace le
  personnage, le droit déplace le stylet. *Déplacer au stick*, sur la même page, n'apparaît que dans ces jeux.
  Essayé avec *Zelda: Phantom Hourglass*. Codes de
  [shocoman](https://github.com/shocoman/Analog-Controls-for-NDS-Games-on-3DS), convertis par
  [bmpriest](https://github.com/bmpriest/ds-emu-dac).
  Pour les sceaux et la signature de *Castlevania: Dawn of Sorrow* (Europe), merci à
  [LagoLunatic](https://github.com/LagoLunatic/DSVEdit) pour les recherches de DSVEdit (licence MIT).
- **PlayStation** : changement de disque (`.m3u`, menu en jeu > Plus > Disque), sticks analogiques
  (manette DualShock), L2/R2, avance rapide (SELECT + R2).
- **Dreamcast** (pas encore dans une release : absente de la 3.0.4) : jeux en `.gdi`, `.chd`, `.cdi`, `.cue`
  ou `.m3u` dans `Games/DC/`. Place ton BIOS `boot.bin` dans `BIOS/dc/` : Floppy ne le fournit pas.
  Stick gauche = stick de la manette, L2/R2 = gâchettes. Pas de cheats ni de retour arrière.
  Chaque jeu a sa propre carte mémoire (VMU), gardée dans `Saves/DC/<jeu>.sav`.
- **Mega Drive** : manette 6 boutons (L1/X/R1 = X/Y/Z, SELECT = Mode).
- **Super Nintendo** : l'émulateur se choisit par jeu avec START. Un jeu laissé en cours sous Snes9x y
  reste, pour garder sa sauvegarde de reprise.
- **PSP** : Floppy se met en retrait et lance PPSSPP v1.20.4, compilé par Floppy et livré dans
  `System/PPSSPP` avec la SDL et les bibliothèques de l'OS Anbernic ; il dessine avec le GPU, par
  le pilote de BaseOS (essayé sur RG34XX-SP avec BaseOS 1.6.0). S'il ne peut pas
  démarrer, Floppy repasse les jeux PSP sur son cœur intégré. Les sauvegardes et
  les réglages de PPSSPP sont dans `Saves/PSP` (`SAVEDATA`, `SYSTEM/ppsspp.ini`), les mêmes que
  ceux du cœur : une mise à jour n'y touche pas. En jeu, on retrouve les raccourcis de Floppy
  (SELECT + R1 / L1 pour sauvegarder / charger un état, R2 maintenu pour l'avance rapide, ou les
  touches choisies dans Floppy) et le
  filtre choisi dans Floppy ; **MENU** ouvre le même menu que sur les autres consoles : *Reprendre*,
  *Sauvegarder*, *Charger*, *Plus* (les réglages de PPSSPP, aux couleurs de Floppy) et *Éjecter*, qui
  ramène à l'étagère. Chaque emplacement montre sa date et son image, et un état n'est jamais écrasé
  depuis ce menu sans confirmation.

## Images des jeux

*Réglages > Réseau > Récupérer les images* (Wi-Fi) habille chaque jeu qui n'a pas encore d'image :

| Console | Image |
|---|---|
| NES, Famicom, SNES, Mega Drive, Master System, Game Gear | la vraie étiquette, découpée dans une photo de la cartouche de la bonne région |
| PlayStation, Dreamcast | la vraie sérigraphie du disque (sinon la jaquette) |
| PSP | la photo du vrai UMD (sinon l'écran titre) |

*Remplacer les images*, juste en dessous, refait tout, images existantes comprises. Pour un seul jeu,
La recherche par titre prend en compte les variantes d’écriture (par exemple *Final Fantasy 7* et *Final Fantasy VII*), certains titres régionaux et la région du fichier. En cas d’ambiguïté, Floppy laisse l’étiquette à choisir dans le Studio.

SELECT ouvre le Studio. On peut aussi poser ses propres images dans `Labels/<CONSOLE>/<nom du jeu>.png`.
Les jaquettes et écrans titres viennent de libretro-thumbnails, ou de son miroir GitHub quand le
serveur de libretro ne répond pas.

## Cheats

*Récupérer les images* télécharge aussi les cheats de chaque jeu qui n'en a pas encore, depuis la
base de libretro (les fichiers `.cht` de RetroArch), dans `Cheats/<CONSOLE>/<nom du jeu>.cht`.
L'écran de fin dit combien de jeux ont reçu leurs cheats.
En jeu, **Menu > Plus > Cheats** liste les codes du jeu : A (ou Gauche / Droite) active ou coupe le code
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
| **SELECT + R2** | avance rapide (PS1, Dreamcast) ; sur PSP, **R2** maintenu |
| **Menu en jeu** | écran, filtres, disque (PS1), retour arrière, Cheats, Statut… |
| **MENU** (PSP) | le même menu ; *Plus* ouvre les réglages de PPSSPP |

**Choisir l'émulateur d'un jeu** : sur l'étagère, **START** sur une cartouche ouvre le sélecteur de
cœur. **◄►** *Changer* passe d'un cœur à l'autre, **A** *Choisir* garde celui affiché pour ce jeu
(il est retenu dans `selected_core.txt`), **B** *Annuler* referme sans rien changer. Là où il
n'y a qu'un cœur (PlayStation, Dreamcast, PSP, Mega Drive, Master System, Game Gear, et Neo Geo, dont le cœur
dépend du format du fichier), il ne se change pas.

## Traduire Floppy

Les textes de l'interface sont en anglais dans le code ; leurs traductions vivent dans `locales/` :

- `locales/floppy.pot` : le modèle, toutes les phrases connues (msgid) avec une traduction vide ;
- `locales/fr.po` : le français.

Pour corriger ou compléter une traduction, ouvre `locales/fr.po` avec [Poedit](https://poedit.net)
ou importe-le dans [Weblate](https://weblate.org), puis régénère le dictionnaire Rust :

```sh
python3 tools/i18n-fr.py
```

Le script (Python, sans dépendance) lit `locales/fr.po` et réécrit `crates/slot-ui/src/i18n_fr.rs`.
Garde tels quels les `{}` et `{n}` (un nom ou un nombre que le code insère) et les commentaires
`#. template` (phrase avec `{}`/`{n}`) et `#. wrap` (mise en page du fichier Rust) : le script s'en
sert. Les entrées vides ou *fuzzy* sont ignorées et restent en anglais.

Limite : il n'y a pas d'extraction automatique depuis le code. L'anglais y est écrit en dur, sans
marqueur, donc `floppy.pot` ne liste que les phrases déjà connues ; une nouvelle phrase de
l'interface doit être ajoutée à la main dans `floppy.pot` et `fr.po`.

## Sources et crédits

Floppy est créé par **[Mikasway](https://github.com/Mikasway)**, avec l’assistance de l’IA : le pixel art, les
nouvelles consoles, les menus et la synchronisation. Il s’appuie aussi sur le travail de beaucoup de monde :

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
- **[Dan Patrick](https://archive.org/details/console-logos-professionally-redrawn-plus-official-versions)** :
  ses logos de consoles ont servi de modèle aux signes PlayStation et Dreamcast, redessinés en
  pixels. Les noms et les signes des consoles restent la propriété de leurs marques.
- **[Anbernic H700 StockOS Modification](https://github.com/cbepx-me/Anbernic-H700-RG-xx-StockOS-Modification)**
  (cbepx-me) : la référence qui a montré comment l'OS Anbernic lance son PPSSPP.
- **L'OS d'origine Anbernic** : la SDL avec le pilote « mali », les bibliothèques de
  `System/PPSSPP/lib/` et la configuration de PPSSPP. Le pilote GPU Mali, propriétaire, n'est pas
  publié ici.
- Émulateurs : [mGBA](https://github.com/mgba-emu/mgba), [gpSP](https://github.com/libretro/gpsp),
  [Gambatte](https://github.com/libretro/gambatte-libretro),
  [Nestopia UE](https://github.com/libretro/nestopia),
  [FCEUmm](https://github.com/libretro/libretro-fceumm), [Snes9x](https://github.com/libretro/snes9x),
  [Snes9x 2005](https://github.com/libretro/snes9x2005) (compilé pour le H700),
  [Genesis Plus GX](https://github.com/libretro/Genesis-Plus-GX) (Eke-Eke, Charles MacDonald ;
  compilé pour le H700, licence non commerciale),
  [PCSX ReARMed](https://github.com/libretro/pcsx_rearmed),
  [DSperate](https://github.com/beebono/DSperate) (Nintendo DS, compilé pour le H700),
  [melonDS](https://github.com/libretro/melonDS),
  [Nodosumi](https://github.com/cloudwithax/nodosumi) v1.4.0 (Dreamcast, issu de Redream,
  compilé pour le H700 avec les correctifs de `cores/nodosumi`),
  [PPSSPP](https://github.com/hrydgard/ppsspp) v1.20.4 (compilé pour le H700, avec les correctifs de
  `cores/ppsspp` : le cœur libretro et le PPSSPP autonome).
- Images : la [LaunchBox Games Database](https://gamesdb.launchbox-app.com) (photos de cartouches,
  de disques et d'UMD) et [libretro-thumbnails](https://github.com/libretro-thumbnails/libretro-thumbnails)
  (jaquettes et écrans titres). Les photos sont téléchargées par la console et restent la propriété
  de leurs auteurs.
- Filtres : lcd1x de jdgleaver (d'après lcd3x de Gigaherz) et psp_color de hunterk et Pokefan531.
- Police de Floppy : [Jersey 10](https://github.com/scfried/soft-type-jersey) (The Soft Type
  Project, licence SIL OFL 1.1), avec son em ajusté pour tomber sur la grille de pixels ; renommée
  « Floppy Pixel » comme le demande la licence.
- Fonds d'écran et écrans de démarrage pixel art : illustrations originales pour Floppy,
  générées avec ImageGen et adaptées à la définition de l'écran.

Le détail des licences est dans `System/licenses/` de chaque release. Floppy est un projet
indépendant, sans lien avec les auteurs de slot. ni avec Anbernic.

## Développement

- Construire et publier une release : `PPSSPP_SDL=DOSSIER tools/make-release.sh VERSION [BASE]`
  (`DOSSIER` : le `out/` de `cores/ppsspp/build-sdl.sh`) produit le zip et
  `versions.json` ; une branche `release-vVERSION` qui les contient est publiée par le workflow
  *Publish release*, puis supprimée. Avant la première publication, indique en deuxième argument le dossier ou le ZIP de base local.
  Tant qu'aucune release ne contient `nestopia_libretro.so` et `melonds_libretro.so`, ajoute-les à
  `System/` de la base ; pour Nestopia :
  [nestopia_libretro.so.zip](https://buildbot.libretro.com/nightly/linux/aarch64/latest/nestopia_libretro.so.zip)
  du buildbot Libretro, décompressé. Ajoute aussi `release-notes.md` à la branche de publication.
- Refaire les listes de photos d'étiquettes : pousser une branche `cart-labels-*` ; le workflow
  *Cart label lists* lance `tools/make-cart-labels.py` et y ajoute les listes et des photos
  d'exemple pour vérifier les découpes.
- Le cœur PPSSPP libretro se construit avec `cores/ppsspp/build.sh`, le PPSSPP autonome
  (`System/PPSSPP/PPSSPPSDL` et `assets-1.20.4/`) avec `cores/ppsspp/build-sdl.sh`.
- Voir `tools/pixel-art/README.md` pour les formats des fonds d'écran et des logos.
- Tests sous Windows (hôte `x86_64-pc-windows-gnu`) : `cargo test --workspace --exclude slot`.
  Le crate `slot` (l'appli) repose sur des API Unix (`statvfs`, `getifaddrs`, `ioctl`…) : ses
  tests tournent sous Linux ou sur la console (`CONSOLE=root@<IP> tools/lab/console-tests.sh`). Les tests propres à
  Linux (KMS, `slot-power` sur sysfs : tout `slot-power/tests/device.rs` est écarté, fuseaux via la libc, rendu GL sans fenêtre) sont écartés par
  `cfg`. Il faut une toolchain MinGW-w64 complète dans le `PATH` (`gcc`, et `as` et `dlltool` de
  binutils ; par exemple `mingw-w64-x86_64-toolchain` de MSYS2) : rustc appelle `dlltool` pour les
  imports `raw-dylib` (getrandom, windows-sys, libloading), `dlltool` appelle `as`, et `cc`
  compile rcheevos et ring. Pas de `zig dlltool` à la place : il ignore `--temp-prefix`, deux
  bibliothèques d'import de `kernel32.dll` se télescopent et les tests plantent
  (`STATUS_ACCESS_VIOLATION`). Avec `zig cc` comme compilateur C, ajouter `-femulated-tls`.
