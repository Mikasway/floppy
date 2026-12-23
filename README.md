<p align="center"><img src=".github/resources/floppy-logo.png" alt="Official Floppy logo, a floppy disk above the word Floppy" width="228"></p>

<h1 align="center">Floppy</h1>

<p align="center"><a href="README.fr.md">Français</a></p>

<p align="center">
<b>Your cartridges on a shelf. Your saves from one console to the next.</b><br>
A retro gaming frontend for the Anbernic RG34XX SP, running on BaseOS.
</p>

<p align="center">
<img src="https://img.shields.io/badge/Anbernic-RG34XX%20SP-555?style=for-the-badge" alt="Console: Anbernic RG34XX SP">
<a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-c0392b?style=for-the-badge" alt="GPL-3.0"></a>
</p>

<p align="center">
<a href="https://github.com/Mikasway/floppy/releases/download/v3.0.4/floppy-v3.0.4-h700.zip"><b>⬇ Download Floppy 3.0.4</b></a> ·
<a href="#installation"><b>Install</b></a> ·
<a href="#whats-new"><b>What’s new</b></a> ·
<a href="#-new-sync-between-consoles"><b>Sync</b></a> ·
<a href="#consoles"><b>Consoles</b></a> ·
<a href="#sources-and-credits"><b>Credits</b></a>
</p>

<p align="center"><img src=".github/resources/floppy-hero.png" alt="Cartridges, discs and UMDs on the Floppy shelf" width="100%"></p>

In Floppy, every game is a **cartridge on a shelf**: pick it, slide it in, play. **Game Boy, Game Boy
Color, GBA, NES, Super Nintendo, Mega Drive, Master System, Game Gear, PlayStation and PSP** each get
their own cartridge, disc or UMD. On the same Wi-Fi, you can pick up a game on another console with
your save.

> **Thank you to [@RetroGameCorps](https://www.youtube.com/@RetroGameCorps) and
> [@TechDweeb](https://www.youtube.com/@TechDweeb).** Your videos are what got me into retro gaming.
> Floppy has a nod to each of you, with two pixel art wallpapers: Retro Game Corps’ green cutting mat
> and TechDweeb’s wooden desk.
>
> *If you ever give Floppy a try on one of your handhelds, I’d love to hear what you think.*

Thanks to [slot.](https://github.com/slot-cfw/slot) for the original idea: Floppy was built from it,
with everything new below.

## Installation

Floppy is the frontend: the shelf, the menus and the emulators. It runs on **BaseOS**, a small system
that takes the place of Anbernic’s on the card. So you install BaseOS first, then Floppy.

**Tested setup**: Floppy 3.0.4 on the RG34XX SP, with BaseOS 1.5.5. The RG34XX SP is the only console
supported today. Other H700 consoles and other screen sizes are planned, not available yet.

### Before you start

- An Anbernic RG34XX SP.
- A microSD card of at least 4 GB for BaseOS, with extra room for your games. One card is enough.
- A computer and a microSD card reader.
- At least two games of your own. Floppy does not come with any.

The console has two card slots. **TF1** (also called SD1) takes the BaseOS card. **TF2** (SD2) can take
a second card, for Floppy and your games. With a single card, everything goes on TF1 and TF2 stays
empty.

⚠️ Installing BaseOS **erases the whole card**. If it is the one that came with the console, copy its
contents to your computer first, or use another card.

### 1. Install BaseOS

Already have BaseOS on your console? Go straight to step 2: there is nothing to erase.

The [official BaseOS guide](https://github.com/pvaibhav/BaseOS/wiki/BaseOS-Install-Guide) shows every
step and gives you the tool to write the card. In short:

1. Download [BaseOS](https://github.com/pvaibhav/BaseOS/releases/latest): the file for the RG34XX SP
   starts with `baseos-rg34xxsp` and ends with `.img.zip`. Unzip it. This link gives you the latest
   version, newer than the one that was tested: if you run into trouble, use
   [1.5.5](https://github.com/pvaibhav/BaseOS/releases/tag/v1.5.5).
2. Write the `.img` file to the card with the tool from the guide. Copying the file over is not enough.
   Wait for the verification to finish, then eject the card safely.
3. Put the card in TF1 and turn the console on. BaseOS expands its storage, then shows
   **ADD FRONTEND TO SD CARD**. That is normal: it is waiting for Floppy.
4. Hold POWER to turn it off.

### 2. Install Floppy

1. Download [Floppy 3.0.4](https://github.com/Mikasway/floppy/releases/download/v3.0.4/floppy-v3.0.4-h700.zip)
   and unzip it.
2. Put the card back in your computer and open the `BASEOS` volume. Do not format it. With two cards,
   open the second one instead, formatted as FAT32 or exFAT with an MBR partition table. Formatting a
   card erases everything on it.
3. Copy **what is inside** the `floppy-v3.0.4` folder, not the folder itself. You should see the
   `System`, `Games` and `BIOS` folders as soon as you open the card.

### 3. Add your games and BIOS files

Put each game in the folder for its console:

| Console | Folder |
|---|---|
| Game Boy, Game Boy Color, GBA | `Games/GB`, `Games/GBC`, `Games/GBA` |
| NES, Super Nintendo | `Games/NES`, `Games/SNES` |
| Mega Drive, Master System, Game Gear | `Games/MD`, `Games/SMS`, `Games/GG` |
| PlayStation, PSP | `Games/PS1`, `Games/PSP` |

**Add at least two games.** With only one, Floppy starts it at power on and never shows the shelf: you
would not be able to reach Wi-Fi or Settings.

Put games directly in these folders and unzip them: Floppy 3.0.4 does not read `.zip` or `.7z` files and
does not look in subfolders. Accepted formats: `.gb` and `.gbc` for Game Boy and Game Boy Color, `.gba`
for GBA. For the other consoles, see `LISEZMOI.txt` (in French), at the root of the card.

A BIOS is a file from the original console. Floppy does not come with any. They go in `BIOS/`:

- **PlayStation**: recommended, `scph5501.bin`, `scph1001.bin` or `scph7001.bin`.
- **PSP**: nothing to add.
- **Neo Geo**: not in 3.0.4. See [Consoles](#consoles) for the `main` branch.
- **Everything else**: no BIOS needed, except for `.fds` NES games, which need `disksys.rom`.

### 4. First boot

1. Eject the card from your computer. With a single card, put it back in TF1. With two, BaseOS goes in
   TF1 and Floppy in TF2. Turn the console on: Floppy asks for the language, then the time.
2. The shelf appears. **Left / Right** pick a game, **L1 / R1** switch consoles and **A** starts the game.
3. In game, **MENU** opens the menu. Hold it to go back to the shelf. On PSP, **MENU** opens PPSSPP’s
   menu, which is in French by default, even if Floppy is in English. Its last button, *Quitter* (*Exit*
   in English), takes you back to the shelf. PPSSPP has its own language setting.
4. On the shelf, **MENU** opens Settings. Connect the console in *System > Wi-Fi*, then run
   *Tools > Fetch Missing Art* to dress up your cartridges.

### Updating

*Settings > System > Check for Updates* looks for a new version of Floppy or BaseOS. With Wi-Fi on, the
console also checks by itself while you are on the shelf, shortly after it starts and then every 6
hours. **A** installs, **B** puts it off.

Coming from an older version of Floppy or slot.? Back up your card, then copy the contents of the new
zip over it. Your games, saves and settings stay. Do not keep anything of yours in `System/`: updates
replace it.

*Coming, on `console-build`*: after three failed starts of a new version, the previous one comes back by
itself. This protection starts with the update after the one that brings it.

### If something goes wrong

- **ADD FRONTEND TO SD CARD stays on screen.** BaseOS cannot find Floppy. Check that `System` is at the
  root of the card, not inside a `floppy-v3.0.4` folder. With a single card, leave TF2 empty. With two,
  Floppy has to be on the one in TF2.
- **The shelf is empty or a game is missing.** Check the folder, the file extension, and that the game is
  not in a `.zip` or a subfolder.
- **The console always opens the same game and holding MENU does nothing.** There is only one game on the
  card. Turn it off, add a second one, turn it back on.
- **A red alarm says the card refuses to write.** Your progress is not being saved. If the screen offers
  it, **SELECT + START** tries to repair the card. If the alarm comes back, copy `Saves/` and `States/`
  to your computer and change cards.
- **Nothing shows up, or BaseOS does not start.** Go back to step 1 with the
  [BaseOS guide](https://github.com/pvaibhav/BaseOS/wiki/BaseOS-Install-Guide), which has its own list of
  questions.

## What’s new

| Available in **Floppy 3.0.4** | In development |
|---|---|
| Batch selection and editing on the shelf, better label search and a Retro Game Corps boot screen. | Automatic collections by series, better protected saves, safer web access, automatic rollback after a failed update and standalone PPSSPP 1.20.4 on `console-build`. Neo Geo on `main`. |

[3.0.4 release notes](https://github.com/Mikasway/floppy/releases/tag/v3.0.4) (in French) · [console-build branch](https://github.com/Mikasway/floppy/tree/console-build)

Everything new from here down to the *Sync* section is on `console-build`, not in a published version
yet. Sync and Gamebit themselves are already in 3.0.4.

### Three scenes and their boot screens

Castlevania, The Legend of Zelda and Mario each have a shelf wallpaper and a matching boot screen with
the official logo. All three are installed and tested on our test RG34XX SP. When the series is
ticked in [Auto Collections](#auto-collections), its shelf picks up that wallpaper by itself.

| Castlevania | The Legend of Zelda | Mario |
| :---: | :---: | :---: |
| ![Floppy logo in front of an abbey under the moon](.github/resources/pixel/boot-castlevania.png) | ![Floppy logo in a forest with mossy ruins](.github/resources/pixel/boot-zelda.png) | ![Floppy logo above a bridge and hills in pixel art](.github/resources/pixel/boot-mario.png) |

### Floppy’s PSP menu

The prototype, on standalone PPSSPP 1.20.4, has been tested on an RG34XX SP. **MENU** opens Floppy’s
panel, **Resume** takes you back to the game and **Eject** returns to the selected UMD. The panel
follows PPSSPP’s language: in French, as in the picture, they read *Reprendre* and *Éjecter*. You can also
save or load a state there, and open the full PPSSPP menu. This menu is still opt-in. To try it, create
an empty file named `Config/psp-pause-menu` on the card.

<p align="center"><img src=".github/resources/pixel/psp-menu.png" alt="Floppy’s PSP menu on an RG34XX SP, in French, with Resume and Eject" width="360"></p>

The picture shows the first test, with two buttons. On the shelf, the disc now fills its UMD shell, and
it keeps its full size when you insert it, just like PS1 discs.

### Better protected saves

- **A copy first.** Before an upload from the web page, a sync or loading an old state replaces a save,
  the previous one is kept in `Backups/`. For a Game Boy, Game Boy Color or GBA game, its entry
  on the web page shows those copies, and *Restore this copy* puts back the one you pick. For the other consoles,
  you put them back by hand; then hold **A** when you start the game.
- **A card that refuses to write.** The save waits in a safe place outside the games volume, and comes
  back as soon as the card accepts it, even after a power off. The alarm names the file and the cause
  (*card full*, for example), or says *don’t turn off* if the save could not be put there.
- **A state loaded by mistake.** Where you were just before loading stays on the card until the next load. Find it in
  *In-game menu > States*, titled *Before Load*. PPSSPP keeps its own states.
- **A linked game.** The save is copied to `Backups/link/` at the start, then checked every 5 seconds.
  If the link drops, Floppy tells you. *Your save is safe* only shows once the card has been read back.

### Safer web access

*Settings > Tools > Gamebit*

The console shows a QR code, an address and a PIN. Open the page on a phone or computer on the same
Wi-Fi to manage your Game Boy, Game Boy Color and GBA games, their saves and their labels. For the
other consoles, *Tools > File Manager* gives you access to the card. The page is in French if your
browser is, and in English otherwise.

- An interrupted game upload picks up where it stopped, as long as Gamebit stays open.
- Free space is shown, and an upload that is too big is refused before it starts.
- If something is refused, the page tells you why: card full, file too big, game open on the console…
- After 5 wrong PINs, the device is locked out. Reopen Gamebit to get a new PIN.
- *Tools > Diagnostic* downloads a report to read over, then attach when you ask for help. It names
  games, never a password, an account name or a Wi-Fi network name.

### Clearer screens

- The slot bar is the same everywhere, with short button hints (*BACK*, *PICK*, *DROP*…), and no text
  runs off the screen any more, with or without Pixel Mode.
- An empty shelf tells you what to do: where to copy games, or how to bring hidden ones back.
- A game that cannot start tells you which file is missing and which folder it goes in: a BIOS, the
  file a `.cue` points to or the first disc of an `.m3u`.
- With a RetroAchievements account (*Settings > Tools*), a trophy counter at the top right of the shelf
  shows the selected game’s achievements.

## 🔗 New: sync between consoles

*Settings > Tools > Sync*

Maybe you have several RG34XX SPs: one in the living room, one in your bag, one for the kids. **Floppy
connects them**: start a game on one, carry on with it on another, with no
cable, no SD card to copy, no account and no cloud. Your game data stays on your Wi-Fi.

**Just once, to link two consoles** (on the same Wi-Fi):

1. On the first one: *Link a Console*. A 4-digit code appears.
2. On the other one: *Enter a Code*, and type that code.

For a third one, do it again from either of the two. After that, **they sync by themselves** whenever
they are on the same Wi-Fi: right after each session, every 10 minutes, or straight away with *Sync
Now*.

| What syncs | How |
|---|---|
| 💾 **Saves** | Changed on one console, it goes to the other. Changed on both, the most recent wins. The one that gets replaced is kept in `Backups/sync/`. |
| ⭐ **Favorites** and ✔️ **finished games** | Whatever you add or remove on one side is added or removed on the other. |
| 🔄 **Floppy updates** | Consoles tell each other about newer versions over Wi-Fi. The update itself is downloaded from GitHub and needs Internet access. |

For PSP, only the `Saves/PSP/SAVEDATA/` folder travels between consoles. PPSSPP’s controls, filters and
save states stay on each device.

Nothing moves while a game is running, a deleted save is never deleted on the other console, and only
consoles linked with the code recognize each other: the shared secret is never sent in the clear over
the network. *Unlink This Console* takes it out of the group without erasing anything.

## ✨ New: Pixel Mode

Three settings that turn the console into a little piece of pixel art, from boot to shelf.

### 🕹️ Pixel Mode

*Settings > Shelf > Pixel Mode*

All of Floppy’s text switches to a **pixel font**: menus, button hints, status bar, labels. Letters are
drawn at their native size, then scaled up block by block with no smoothing: they stay sharp at every
size, including accents, Œ and −. Floppy restarts when you change this setting, as it does for the
language.

### 🌆 Pixel art wallpapers

*Settings > Shelf > Wallpaper*

<table>
<tr><td align="center"><img src="card/System/Wallpapers/Floppy.png" alt="Floppy" width="200"><br>Floppy</td><td align="center"><img src="card/System/Wallpapers/Cosmos.png" alt="Cosmos" width="200"><br>Cosmos</td><td align="center"><img src="card/System/Wallpapers/Cr%C3%A9puscule.png" alt="Dusk (Crépuscule)" width="200"><br>Crépuscule</td></tr>
<tr><td align="center"><img src="card/System/Wallpapers/D%C3%A9sert.png" alt="Desert (Désert)" width="200"><br>Désert</td><td align="center"><img src="card/System/Wallpapers/For%C3%AAt.png" alt="Forest (Forêt)" width="200"><br>Forêt</td><td align="center"><img src="card/System/Wallpapers/Montagnes.png" alt="Mountains (Montagnes)" width="200"><br>Montagnes</td></tr>
<tr><td align="center"><img src="card/System/Wallpapers/Ville%20la%20nuit.png" alt="City at night (Ville la nuit)" width="200"><br>Ville la nuit</td><td align="center"><img src="card/System/Wallpapers/TechDweeb.png" alt="TechDweeb" width="200"><br>TechDweeb</td><td align="center"><img src="card/System/Wallpapers/Retro%20Game%20Corps.png" alt="Retro Game Corps" width="200"><br>Retro Game Corps</td></tr>
</table>

The seven original pixel art scenes are back, from **Cosmos** to **Ville la nuit**. **TechDweeb** and
**Retro Game Corps** complete the set, framed for the 720 × 480 screen. A new card starts on
**Floppy**. Your own wallpapers go in `Wallpapers/`.

The faceplate follows the console of the selected cartridge. Nine styles, light and dark, come from
[slot. for Android](https://github.com/Baggio94/slot-for-android), including separate NES and Famicom
ones. On **PlayStation 1**, you see the CD bay with its spindle and optical pickup. On **PSP**, the UMD
bay shows its rails and latch. The drives are seen from above, empty, in light and dark themes. The CD
or UMD stays a separate piece during the insert animation.

This sheet shows the new disc drive faceplates from the `main` branch.

<p align="center"><img src=".github/resources/pixel/facades.png" alt="Floppy’s eleven faceplates, including the empty PS1 and PSP drives, in light and dark" width="100%"></p>

<a id="boot-logo"></a>

### 🚀 Pick your boot screen

*Settings > System > Boot Screen*

<p align="center"><img src=".github/resources/pixel/demarrage.png" alt="The Floppy logo and the Pixel Aube, Pixel Nuit, Pixel Cosmos and Pixel Rétro variants" width="100%"></p>

| Choice | What shows at power on |
|---|---|
| **Floppy** | the Floppy logo |
| **Original** | the console’s original logo, which Floppy keeps aside |
| **Pixel Aube**, **Pixel Nuit**, **Pixel Cosmos**, **Pixel Rétro** | one of the four pixel art screens |
| **Retro Game Corps** | a pixel art tribute on the channel’s green mat |
| **Castlevania**, **Mario**, **The Legend of Zelda** (`console-build`) | the screen that matches the wallpaper |

Your choice is written to the boot partition as soon as you change it, and shows at the next power on.
To add a screen, put a 24-bit `.bmp` in `Bootscreens/` at the root of the card. Floppy scales the
picture without smoothing to fill the screen and crops it from the center. A `Config/bootlogo.bmp`
still wins over this setting.

## On the shelf, the same for every console

| Button | Action |
|---|---|
| **START** | choose the game’s emulator: the cartridge opens on its board, Left / Right moves the chip, A keeps that choice for this game |
| **SELECT** | the Studio: change the game’s label (a real label cut out of a photo, box art, or a handwritten title) |
| **Hold X** | mark the game **Finished**: a yellow pixel art ✔ shows on the game; do it again to remove it |
| **Y** | favorite |

On Super Nintendo, START offers Snes9x 2005 Plus (fast) or Snes9x (accurate), like mGBA / gpSP on GBA.
Consoles with a single emulator show their chip alone. Every console has its own board: the cartridge
PCB for NES, SNES, Mega Drive, Master System or Game Gear (with the contacts for its slot), the
PlayStation or PSP motherboard for a disc or UMD. As on GBA, the board sits in its housing: the back of
the cartridge shell, in its color, or the console’s open case (the gray PS1 with its ports, the PSP with
its oval shape).

*Finished* is also in the in-game menu. When you land on a console’s shelf, its name tells you how far
along you are: *SUPER NINTENDO · 3/36 FINISHED*.

### Auto Collections

*Settings > Shelf > Auto Collections* (`console-build` branch)

Tick what you want on the wall: **Completed**, for your finished games, and every series you have at
least two games of (*The Legend of Zelda*, *Final Fantasy*…). Floppy works out the series from the file
name and sorts its games by release date. At the top of the shelf, a frame shows the series name, with
an emblem for the best known ones.

Ticked shelves come right after Favorites: from there, **L2 / R2** move from one to the next. A
`Wallpapers/Collections/<name>.png` picture is used as the wallpaper of the shelf with that name.

The hand-made collections of version 3.0.4 are going away. Their `Collections/*.txt` files stay on the
card, but Floppy no longer reads them. If you already had finished games, the **Completed** shelf is
ticked for you.

### Hide games or a shelf

*Hold SELECT* (`console-build` branch)

Hold **SELECT** on a console’s shelf or in Favorites: the game in front of you is ticked. Tick or untick
the others with **A** (*PICK* / *DROP*), then press **SELECT** (*VISIBLE*).

| Button | Action |
|---|---|
| **X** | hide the ticked games. ROMs and saves stay on the card |
| **Y** | show them again |
| **START** | hide the shelf of the console you are on, or show it again |
| **B** | leave (*BACK*) |

## Highlights

- 🔗 **Local sync** for saves, favorites and finished games. Consoles also tell each other about
  available updates. See [sync](#-new-sync-between-consoles).
- 🎮 **Ten consoles, one shelf.** Game Boy, GBC, GBA, NES, SNES, Mega Drive, Master System, Game Gear,
  PS1 and PSP, with the right emulators already installed.
- 🧩 **Real cartridges.** Every game takes the shape and color of its original cartridge, based on its
  region and publisher: NES or Famicom (Namco, Konami…), US SNES or Super Famicom, European, Japanese,
  EA, Accolade or Codemasters Mega Drive, Virtua Racing, Sonic & Knuckles, Master System or Mark III…
  and Zelda in gold.
- 🏷️ **Real labels.** *Fetch Missing Art* cuts the label out of a photo of the real cartridge, the disc
  print out of a photo of the real PS1 disc, and puts the photo of the real UMD on PSP games. Press
  SELECT on a game to pick another one.
- ✔️ **Finished games**: hold X to put a yellow ✔ on games you have finished and count them, console by
  console. On `console-build`, they also get their own *Completed* shelf, which you tick in Auto
  Collections.
- 📚 **Auto Collections** (`console-build`): one shelf per series, in release order. See
  [Auto Collections](#auto-collections).
- 💾 **Protected saves** (`console-build`): the old one is copied before it is replaced. See
  [saves](#better-protected-saves).
- 🪄 **Cheats**: codes from the libretro database (Game Genie, Action Replay, GameShark…) come with the
  art, and you tick them in the in-game menu.
- 🔌 **A board for every console**: START opens the cartridge (or disc) on its console’s circuit board,
  from the NES to the PSP motherboard.
- 🚀 **PSP with GPU rendering.** Floppy goes back to the shelf when you quit PPSSPP.
- ⚡ **Fast.** CPU at full speed during console games, Snes9x 2005 by default on SNES, PS1 rendering on
  a second core, real fast forward.
- 🖼️ **Screen filters**: Sharp, Crisp, Smooth, Scanlines, CRT, LCD 1x and LCD PSP, full screen or
  original aspect ratio. LCD 1x and LCD PSP work on every console, including Game Boy, GBA and PSP.
- 👾 **Pixel Mode** with its own font, nine pixel art wallpapers and a choice of boot screens.
- 🇫🇷 **In French or English**, your choice. PPSSPP’s menu has its own language setting, French by
  default.
- 🔄 **Updates from the console**, straight from this repository.

## Consoles

| Console | Folder | Emulator | On the shelf |
|---|---|---|---|
| **Game Boy / Color** | `GB` `GBC` | mGBA, Gambatte | Game Boy cartridge |
| **Game Boy Advance** | `GBA` | mGBA, gpSP | GBA cartridge |
| **NES / Famicom** | `NES` | FCEUmm; Nestopia by default on `console-build` | NES or Famicom cartridge, with its real label |
| **Super Nintendo** | `SNES` | Snes9x 2005 Plus (fast) or Snes9x (accurate) | US or Super Famicom / PAL cartridge |
| **Mega Drive / Genesis** | `MD` | Genesis Plus GX | cartridge for its region and publisher |
| **Master System** | `SMS` | Genesis Plus GX | Master System or Mark III cartridge |
| **Game Gear** | `GG` | Genesis Plus GX | Game Gear cartridge |
| **PlayStation** | `PS1` | PCSX ReARMed | disc with its real print |
| **PSP** | `PSP` | standalone PPSSPP (GPU), PPSSPP core as a fallback | UMD |
| **Neo Geo AES / MVS** (`main` branch) | `NEOGEO` | FinalBurn Neo (.zip), Geolith (.neo) | Neo Geo cartridge and faceplate |

- **Neo Geo** (`main` branch): put your games in `Games/NEOGEO/`. Floppy picks the core from the format.
  - **FinalBurn Neo** for `.zip` romsets. Keep the original file name (`mslug.zip`, for example) and use a
    romset that matches your version of the core. Put the `neogeo.zip` BIOS in `BIOS/fbneo/`, unless your
    romset already includes it. Install a Linux ARM64 core that works with your BaseOS as
    `Cores/fbneo_libretro.so`, at the root of Floppy. The `Cores/` folder is kept across updates.
    [FinalBurn Neo documentation](https://docs.libretro.com/library/fbneo/) · [Linux ARM64 builds published by Libretro](https://buildbot.libretro.com/nightly/linux/aarch64/latest/)
  - **Geolith** for `.neo` cartridges. Put `aes.zip` or `neogeo.zip` in `BIOS/`. Floppy prefers the AES if
    both BIOS files are there. In MVS mode, **SELECT** adds a credit. If a cartridge and a romset have the
    same name, Floppy keeps the `.neo` one. Rename the cartridge to show both.
    [Geolith documentation](https://docs.libretro.com/library/geolith/)
- **NES**: on `console-build`, START lets you pick the emulator for each game. A game that already has save states
  on FCEUmm stays on it.
- **PlayStation**: disc swapping (`.m3u`, in-game menu > Disc), analog sticks (DualShock controller),
  L2/R2, fast forward (SELECT + R2). On `console-build`, a multi-disc game shows up once, under the name
  of its `.m3u`, placed in the same folder as the discs.
- **Mega Drive**: 6-button controller (L1/X/R1 = X/Y/Z, SELECT = Mode).
- **Super Nintendo**: START lets you pick the emulator for each game. A game you left partway
  through on Snes9x stays on it, to keep its resume state.
- **PSP**. In version 3.0.4, Floppy launches Anbernic’s PPSSPP. The `console-build` branch ships standalone
  PPSSPP 1.20.4, built for Floppy, in `System/PPSSPP`. If it cannot start, Floppy moves PSP games back to
  its built-in core. PPSSPP’s saves and settings are in `Saves/PSP` (`SAVEDATA`, `SYSTEM/ppsspp.ini`), the
  same ones the core uses: an update does not touch them. In game, you get Floppy’s shortcuts (SELECT + R1 /
  L1 to save / load a state, hold R2 to fast forward) and the filter you chose in Floppy; **MENU** opens
  PPSSPP’s menu, and its last button, *Quitter* (*Exit* in English), takes you back to Floppy.

## Game art

*Settings > Tools > Fetch Missing Art* (Wi-Fi) dresses up every game that has no picture yet:

| Console | Picture |
|---|---|
| NES, Famicom, SNES, Mega Drive, Master System, Game Gear | the real label, cut out of a photo of the cartridge from the right region |
| PlayStation | the real disc print (or the box art) |
| PSP | a photo of the real UMD (or the title screen) |

*Replace All Art*, just below, redoes everything, including pictures you already have.
The title search handles spelling variants (*Final Fantasy 7* and *Final Fantasy VII*, for example), some regional titles and the file’s region. When in doubt, Floppy leaves the label for you to pick in the Studio.

SELECT opens the Studio. You can also add your own pictures as `Labels/<CONSOLE>/<game name>.png`.
Box art and title screens come from libretro-thumbnails, or from its GitHub mirror when the libretro
server does not answer.

## Cheats

*Fetch Missing Art* also downloads cheats for every game that has none yet, from the libretro database
(RetroArch `.cht` files), to `Cheats/<CONSOLE>/<game name>.cht`. The final screen tells you how many
games got cheats.
In game, **Menu > Cheats** lists the game’s codes: A (or Left / Right) turns the selected code on or off,
L1 / R1 jump a page, B goes back to the menu. Your choice is kept in the file, and active cheats come back
the next time you start the game.

You can put your own `.cht` files (RetroArch format) in the same place: they are never replaced. Cheats
work on Game Boy, GBC, GBA, NES, SNES, Mega Drive, Master System, Game Gear and PS1; PSP goes through
PPSSPP, which has its own cheats. They are off during a linked game.

## In-game controls

| Buttons | Action |
|---|---|
| **SELECT + A / B** | previous / next screen filter |
| **SELECT + Y** | full screen ⇄ original aspect ratio |
| **SELECT + R1 / L1** | save / load a state (PSP included) |
| **SELECT + R2** | fast forward (PS1); on PSP, hold **R2** |
| **In-game menu** | screen, filters, disc (PS1), rewind, Cheats, Finished… |
| **MENU** (PSP) | PPSSPP menu; *Quitter* (*Exit* in English) takes you back to Floppy |

## Sources and credits

Floppy brings together the work of a lot of people:

- **[slot.](https://github.com/slot-cfw/slot)** (Brandon Kowalski, slot-cfw): thank you for the starting
  point, the art by [Markus](https://github.com/MarkusMaribu) and **BaseOS**, the system Floppy runs on.
- **[slot. for Android](https://github.com/Baggio94/slot-for-android)** (Baggio94): the molds for the
  NES / Famicom, Super Nintendo, Mega Drive, Master System and Game Gear cartridges, drawn by Siham from
  [ScreenScraper](https://www.screenscraper.fr)’s *support-2D* pictures, and the choice of each
  cartridge’s shape and color (`home.rs`, `famicom.tsv`, `home_shells.tsv`).
- **[slot.ps1](https://github.com/gmaster1998/slot.ps1)** (gmaster1998): the starting point for
  PlayStation and Super Nintendo support.
- **[Slot. for the TrimUI Brick](https://github.com/LordNordyx/Slot-Brick)** (LordNordyx): the prebuilt
  FCEUmm, Snes9x and PCSX ReARMed cores, the photo lists for NES, Famicom, SNES and PS1, the label
  cutting method and its list generator (adapted here in `tools/make-cart-labels.py` for PSP and the Sega
  consoles), and the game name lookup (`thumbs.rs`).
- **[Anbernic H700 StockOS Modification](https://github.com/cbepx-me/Anbernic-H700-RG-xx-StockOS-Modification)**
  (cbepx-me): the reference that showed how Anbernic’s OS launches its PPSSPP.
- **Anbernic’s stock OS**: the standalone PPSSPP, its SDL with the “mali” driver and its configuration.
  The Mali GPU driver is proprietary and is not published here.
- Emulators: [mGBA](https://github.com/mgba-emu/mgba), [gpSP](https://github.com/libretro/gpsp),
  [Gambatte](https://github.com/libretro/gambatte-libretro),
  [FCEUmm](https://github.com/libretro/libretro-fceumm),
  [Nestopia UE](https://github.com/libretro/nestopia), [Snes9x](https://github.com/libretro/snes9x),
  [Snes9x 2005](https://github.com/libretro/snes9x2005) (built for the H700),
  [Genesis Plus GX](https://github.com/libretro/Genesis-Plus-GX) (Eke-Eke, Charles MacDonald; built for
  the H700, non-commercial license),
  [PCSX ReARMed](https://github.com/libretro/pcsx_rearmed),
  [PPSSPP](https://github.com/hrydgard/ppsspp) v1.20.4 (built for the H700, with the patch in
  `cores/ppsspp`).
- Pictures: the [LaunchBox Games Database](https://gamesdb.launchbox-app.com) (photos of cartridges, discs
  and UMDs) and [libretro-thumbnails](https://github.com/libretro-thumbnails/libretro-thumbnails) (box art
  and title screens). The console downloads the photos, and they remain the property of their authors.
- Filters: lcd1x by jdgleaver (based on lcd3x by Gigaherz) and psp_color by hunterk and Pokefan531.
- Pixel Mode font: [Jersey 10](https://github.com/scfried/soft-type-jersey) (The Soft Type Project, SIL OFL
  1.1 license), with its em adjusted to land on the pixel grid; renamed “Floppy Pixel” as the license
  requires.
- Pixel art wallpapers and boot screens: original illustrations for Floppy, generated with ImageGen and
  adapted to the screen’s resolution.

Full license details are in `System/licenses/` in every release. Floppy is an independent project, not
affiliated with the authors of slot. or with Anbernic.

## Development

- To build and publish a release: `tools/make-release.sh VERSION [BASE]` makes the zip and
  `versions.json`; a `release-vVERSION` branch containing them is published by the *Publish release*
  workflow, then deleted. Before the first release, pass the local base folder or ZIP as the second argument. Also add `release-notes.md` to the release branch.
- To rebuild the label photo lists: push a `cart-labels-*` branch; the *Cart label lists* workflow runs
  `tools/make-cart-labels.py` and adds the lists to it, with sample photos to check the cuts.
- The PPSSPP libretro core is built with `cores/ppsspp/build.sh`.
- See `tools/pixel-art/README.md` for the wallpaper and logo formats.
