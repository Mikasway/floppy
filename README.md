<h1 align="center"><img src=".github/resources/floppy-logo.png" alt="Floppy" width="152"></h1>

<p align="center">
<b>Your cartridges on a shelf. Your saves from one console to the next.</b><br>
A retro gaming frontend for the Anbernic RG34XX SP, running on BaseOS.<br>
<a href="README.fr.md">Français</a>
</p>

<p align="center"><img src=".github/resources/floppy-shelf.gif" alt="The Floppy shelf in Pixel Mode: Super Nintendo cartridges go by, then a Mega Drive cartridge slides into the slot" width="720"></p>

<p align="center"><sub>The shelf in Pixel Mode, at the RG34XX SP’s screen size. Taken from a development build: the bar at the bottom can look different in the version you download.</sub></p>

<p align="center"><a href="https://github.com/Mikasway/floppy/releases/download/v3.0.4/floppy-v3.0.4-h700.zip"><img src=".github/resources/download-en.png" alt="Download Floppy 3.0.4" width="312"></a></p>

<p align="center">Version 3.0.4 for the RG34XX SP · <a href="https://github.com/Mikasway/floppy/releases/tag/v3.0.4">Release notes</a> (in French) · Free, under the <a href="LICENSE">GPL-3.0</a> license</p>

<p align="center">Made for the <b>Anbernic RG34XX SP</b> (H700 chip), the only console supported today. Other H700 consoles are planned, not available yet.</p>

<p align="center">
<a href="#installation"><b>Install</b></a> ·
<a href="#-new-sync-between-consoles"><b>Sync</b></a> ·
<a href="#-new-pixel-mode"><b>Pixel Mode</b></a> ·
<a href="#consoles"><b>Consoles</b></a> ·
<a href="#roadmap"><b>Roadmap</b></a> ·
<a href="#in-the-works"><b>In the works</b></a> ·
<a href="#sources-and-credits"><b>Credits</b></a>
</p>

In Floppy, every game is a **cartridge on a shelf**: pick it, slide it in, play.

## Highlights

- **Real cartridges, real labels.** Every game takes the shape and color of its original cartridge, disc or
  UMD. Its label downloads over Wi-Fi.
- **Ten consoles, one shelf.** Game Boy, Game Boy Color, GBA, NES, Super Nintendo, Mega Drive, Master System,
  Game Gear, PlayStation and PSP, with the emulators already installed.
- **Sync between consoles.** Saves, favorites and finished games move from one console to another over your
  own Wi-Fi, with no account and no cloud. [See sync](#-new-sync-between-consoles).
- **Pixel Mode.** Its own font, nine wallpapers and pixel art boot screens.
  [See Pixel Mode](#-new-pixel-mode).
- **Everything you need in game.** Screen filters, save states, fast forward, cheats, and a check mark on the
  games you have finished.

<details>
<summary><b>Everything else, in detail</b></summary>

- **The exact shape.** Based on the game’s region and publisher: NES or Famicom (Namco, Konami…), US SNES or
  Super Famicom, European, Japanese, EA, Accolade or Codemasters Mega Drive, Virtua Racing, Sonic & Knuckles,
  Master System or Mark III… and Zelda in gold.
- **Labels.** *Fetch Missing Art* cuts the label out of a photo of the real cartridge, the disc print out of a
  photo of the real PS1 disc, and puts the photo of the real UMD on PSP games.
- **Finished games.** Hold X to put a yellow pixel art check mark on a game, and Floppy counts them for you,
  console by console.
- **A board for every console.** START opens the cartridge or disc on its console’s circuit board, from the
  NES to the PSP motherboard.
- **PSP with GPU rendering.** Floppy goes back to the shelf when you quit PPSSPP.
- **Fast.** CPU at full speed during console games, Snes9x 2005 by default on SNES, PS1 rendering on a second
  core, real fast forward.
- **Screen filters.** Sharp, Crisp, Smooth, Scanlines, CRT, LCD 1x and LCD PSP, full screen or original aspect
  ratio. LCD 1x and LCD PSP work on every console, including Game Boy, GBA and PSP.
- **In French or English**, your choice. PPSSPP’s menu has its own language setting, French by default.
- **Updates from the console**, straight from this repository.

</details>

**What you download today**: everything on this page is in version 3.0.4, except what is under
[Roadmap](#roadmap) and [In the works](#in-the-works), and the bar at the bottom of the two shelf pictures.

Thank you to [@RetroGameCorps](https://www.youtube.com/@RetroGameCorps) and
[@TechDweeb](https://www.youtube.com/@TechDweeb), who got me into retro gaming.
[There is a nod to them further down](#thank-you).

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
- **Neo Geo**: not in 3.0.4. See [In the works](#neo-geo).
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
| **Saves** | Changed on one console, it goes to the other. Changed on both, the most recent wins. The one that gets replaced is kept in `Backups/sync/`. |
| **Favorites** and **finished games** | Whatever you add or remove on one side is added or removed on the other. |
| **Floppy updates** | Consoles tell each other about newer versions over Wi-Fi. The update itself is downloaded from GitHub and needs Internet access. |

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

<p align="center"><img src=".github/resources/pixel/etagere-gba.png" alt="A GBA cartridge on the shelf in Pixel Mode, in front of the Forêt wallpaper" width="720"></p>

<p align="center"><sub>Pixel Mode on the Forêt wallpaper. Development build: the bar at the bottom can look different on yours.</sub></p>

### 🌆 Pixel art wallpapers

*Settings > Shelf > Wallpaper*

<table>
<tr><td width="33%" align="center" valign="top"><img src="card/System/Wallpapers/Floppy.png" alt="Floppy" width="240"><br>Floppy</td><td width="33%" align="center" valign="top"><img src="card/System/Wallpapers/Cosmos.png" alt="Cosmos" width="240"><br>Cosmos</td><td width="33%" align="center" valign="top"><img src="card/System/Wallpapers/Cr%C3%A9puscule.png" alt="Dusk (Crépuscule)" width="240"><br>Crépuscule</td></tr>
<tr><td width="33%" align="center" valign="top"><img src="card/System/Wallpapers/D%C3%A9sert.png" alt="Desert (Désert)" width="240"><br>Désert</td><td width="33%" align="center" valign="top"><img src="card/System/Wallpapers/For%C3%AAt.png" alt="Forest (Forêt)" width="240"><br>Forêt</td><td width="33%" align="center" valign="top"><img src="card/System/Wallpapers/Montagnes.png" alt="Mountains (Montagnes)" width="240"><br>Montagnes</td></tr>
<tr><td width="33%" align="center" valign="top"><img src="card/System/Wallpapers/Ville%20la%20nuit.png" alt="City at night (Ville la nuit)" width="240"><br>Ville la nuit</td><td width="33%" align="center" valign="top"><img src="card/System/Wallpapers/Formats/720x480/TechDweeb.png" alt="TechDweeb" width="240"><br>TechDweeb</td><td width="33%" align="center" valign="top"><img src="card/System/Wallpapers/Formats/720x480/Retro%20Game%20Corps.png" alt="Retro Game Corps" width="240"><br>Retro Game Corps</td></tr>
</table>

A new card starts on **Floppy**. **TechDweeb** and **Retro Game Corps** are framed for the 720 × 480
screen. Your own wallpapers go in `Wallpapers/`.

The faceplate follows the console of the selected cartridge. Nine styles, light and dark, come from
[slot. for Android](https://github.com/Baggio94/slot-for-android), including separate NES and Famicom
ones. Floppy adds its own for PlayStation and PSP.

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

Your choice is written to the boot partition as soon as you change it, and shows at the next power on.
To add a screen, put a 24-bit `.bmp` in `Bootscreens/` at the root of the card. Floppy scales the
picture without smoothing to fill the screen and crops it from the center. A `Config/bootlogo.bmp`
still wins over this setting.

## Consoles

| Console | Folder | Emulator |
|---|---|---|
| **Game Boy / Color** | `GB` `GBC` | mGBA, Gambatte |
| **Game Boy Advance** | `GBA` | mGBA, gpSP |
| **NES / Famicom** | `NES` | FCEUmm |
| **Super Nintendo** | `SNES` | Snes9x 2005 Plus (fast) or Snes9x (accurate) |
| **Mega Drive / Genesis** | `MD` | Genesis Plus GX |
| **Master System** | `SMS` | Genesis Plus GX |
| **Game Gear** | `GG` | Genesis Plus GX |
| **PlayStation** | `PS1` | PCSX ReARMed |
| **PSP** | `PSP` | Anbernic’s PPSSPP (GPU), PPSSPP core as a fallback |

<details>
<summary><b>Good to know for PlayStation, Mega Drive, Super Nintendo and PSP</b></summary>

- **PlayStation**: disc swapping (`.m3u`, in-game menu > Disc), analog sticks (DualShock controller), L2/R2,
  fast forward (SELECT + R2).
- **Mega Drive**: 6-button controller (L1/X/R1 = X/Y/Z, SELECT = Mode).
- **Super Nintendo**: START lets you pick the emulator for each game. A game you left partway through on
  Snes9x stays on it, to keep its resume state.
- **PSP**: Floppy launches Anbernic’s PPSSPP, included in `System/PPSSPP`. If it cannot start, Floppy moves
  PSP games back to its built-in core. Saves and settings are in `Saves/PSP` (`SAVEDATA`,
  `SYSTEM/ppsspp.ini`), the same ones the core uses: an update does not touch them. In game, you get Floppy’s
  shortcuts and the filter you chose in Floppy. **MENU** opens PPSSPP’s menu, and its last button, *Quitter*
  (*Exit* in English), takes you back to Floppy.

</details>

## On the shelf, the same for every console

| Button | Action |
|---|---|
| **START** | choose the game’s emulator: the cartridge opens on its board, Left / Right moves the chip, A keeps that choice for this game |
| **SELECT** | the Studio: change the game’s label (a real label cut out of a photo, box art, or a handwritten title) |
| **Hold X** | mark the game **Finished**: a yellow pixel art check mark shows on the game; do it again to remove it |
| **Y** | favorite |
| **Hold Y** | add to a collection, or take the game out of the open one |

*Finished* is also in the in-game menu. When you land on a console’s shelf, its name tells you how far
along you are: *SUPER NINTENDO · 3/36 FINISHED*.

<details>
<summary><b>What START shows you</b></summary>

On Super Nintendo, START offers Snes9x 2005 Plus (fast) or Snes9x (accurate), like mGBA / gpSP on GBA.
Consoles with a single emulator show their chip alone. Every console has its own board: the cartridge
PCB for NES, SNES, Mega Drive, Master System or Game Gear (with the contacts for its slot), the
PlayStation or PSP motherboard for a disc or UMD. As on GBA, the board sits in its housing: the back of
the cartridge shell, in its color, or the console’s open case (the gray PS1 with its ports, the PSP with
its oval shape).

</details>

## In-game controls

| Buttons | Action |
|---|---|
| **SELECT + A / B** | previous / next screen filter |
| **SELECT + Y** | full screen ⇄ original aspect ratio |
| **SELECT + R1 / L1** | save / load a state (PSP included) |
| **SELECT + R2** | fast forward (PS1); on PSP, hold **R2** |
| **In-game menu** | screen, filters, disc (PS1), rewind, Cheats, Finished… |
| **MENU** (PSP) | PPSSPP menu; *Quitter* (*Exit* in English) takes you back to Floppy |

## Game art

<details>
<summary><b>Where labels come from, and how to add your own</b></summary>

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

</details>

## Cheats

<details>
<summary><b>Get them, turn them on, add your own</b></summary>

*Fetch Missing Art* also downloads cheats for every game that has none yet, from the libretro database
(RetroArch `.cht` files), to `Cheats/<CONSOLE>/<game name>.cht`. The final screen tells you how many
games got cheats.
In game, **Menu > Cheats** lists the game’s codes: A (or Left / Right) turns the selected code on or off,
L1 / R1 jump a page, B goes back to the menu. Your choice is kept in the file, and active cheats come back
the next time you start the game.

You can put your own `.cht` files (RetroArch format) in the same place: they are never replaced. Cheats
work on Game Boy, GBC, GBA, NES, SNES, Mega Drive, Master System, Game Gear and PS1; PSP goes through
PPSSPP, which has its own cheats. They are off during a linked game.

</details>

## Gamebit, the web page

<details>
<summary><b>Manage your games from a browser</b></summary>

*Settings > Tools > Gamebit*

The console shows a QR code, an address and a PIN. Open the page on a phone or computer on the same
Wi-Fi to manage your Game Boy, Game Boy Color and GBA games, their saves and their labels. For the
other consoles, *Tools > File Manager* gives you access to the card.

</details>

## Roadmap

Everything planned for Floppy, idea by idea, and how far along each one is. What is done is not in version 3.0.4:
it will come with the next one. There are no dates here, and the list can change along the way.

<!-- roadmap:start -->
**Updated: 2 January 2027**

✅ **49 done**, in the next version · 🔨 **22 in progress** · 📝 **4 to come**

<details open>
<summary><b>Your saves</b> · ✅ 6 · 🔨 1</summary>

- ✅ **Choose between two saves.** When a game moved forward on two consoles, Floppy asks which one to play and keeps the other.
- ✅ **Go back to an older save.** Floppy keeps copies of your progress, and you put back the one you want.
- ✅ **Find a moment of your game again.** Go back to the start of your session or to just before a load, with a small dated picture.
- ✅ **Updates with a way back.** If a new version does not start, the previous one comes back by itself.
- ✅ **The moving bag.** Saves, favorites, finished games, history, play time and settings in one file, packed and unpacked from the web page.
- ✅ **Bring over an old card.** Get favorites, history and saves from another card, without writing anything to it.
- 🔨 **Know which save failed.** If the card refuses a save, the alarm says which game it is and why.<br>*Already there:* the alarm says which game and why, names every refused save one after the other and tells you when the card is out; a PSP game or a PC game warns before it starts if the card is full or locked, and says on the way back if a save is missing; the save of a Neo Geo game, in `.zip` or `.neo`, is kept if the card is full, then written once there is room again; Famicom disks and DS games also tell you when a save was left empty or cut short; an old copy no longer passes for the latest; a quick state the card refuses is kept in memory and tried again; Floppy does not shut down on the only copy of a save or of a save state. *Still to do:* a test on the console with a Neo Geo game in `.neo`.

</details>

<details>
<summary><b>The shelf and your games</b> · ✅ 10</summary>

- ✅ **Check your games.** The console spots incomplete games before you start them.
- ✅ **Search for a game.** Type a title: Floppy looks on every console and takes you to the game.
- ✅ **Sort the shelf by your habits.** Put the games you really play at the front.
- ✅ **Draw a game at random.** Hold B on the shelf: it glides to a random game.
- ✅ **Make your own collections.** Mix games from several consoles, choose their order and a cover. A wall shows your favorites large and all your collections.
- ✅ **Sort games by status.** To Try, Playing and On Hold, on top of Finished.
- ✅ **A list or grid view.** Your choice for each shelf. Cartridges stay the default view.
- ✅ **The mystery box.** Five minutes on a game you never started, then keep it or move on to the next.
- ✅ **Your year in games.** The games you played this year, the ones you finished and your time per console. You can turn it off.
- ✅ **Smooth out fast scrolling on the PS1 shelf.** Hold Left or Right to scroll the shelf. Floppy loads cover art without holding up the next frame. Tested on PS1, GBA, and PSP.

</details>

<details open>
<summary><b>Between consoles, computer and phone</b> · ✅ 4 · 🔨 2</summary>

- ✅ **Your progress on your RomM server.** Games come from your server, and your saves are kept there: they leave after you play and come back on your other consoles.
- ✅ **Resume an interrupted upload.** An upload from the web page picks up where it stopped, and free space is shown.
- ✅ **Manage your games from your phone.** Set a status, add to favorites or put in a collection several games at once from the web page.
- ✅ **Import an existing library.** Bring over the pictures and descriptions you prepared for another frontend.
- 🔨 **Sync your choices.** Your lists and notes follow you from one console to another.<br>*Already there:* favorites, finished games, notes, statuses, hidden games and play time. *Still to do:* a test between two consoles.
- 🔨 **Back up to a computer.** Your progress copied automatically to a computer or a drive at home.<br>*Already there:* copying to a WebDAV network drive, set up in Gamebit, tested from the console to a test server on a computer: 139 files copied, all identical, and the copy picked up by itself after a pause. *Still to do:* a test with a real network drive bought in a store.

</details>

<details open>
<summary><b>While you play</b> · ✅ 8 · 🔨 3</summary>

- ✅ **The same in-game menu everywhere.** Resume, Save, Load, More and Eject, always in the same place. On PSP too, with the date and picture of each save.
- ✅ **Notes and manuals.** Write a note about a game and read its manual as pictures, page by page, without leaving it.
- ✅ **No old picture at launch.** A game that is loading never shows the picture of the previous one.
- ✅ **See the controls on demand.** The buttons that matter on each screen and the game’s shortcuts, when you ask for them.
- ✅ **Hardcore mode for achievements.** Play without save states or help. Normal mode stays the default, and points count as casual.
- ✅ **Snappy buttons without slowdowns.** Floppy eases off the responsiveness setting by itself if a game can no longer keep up.
- ✅ **Lighter rewind.** Go back in time without slowing the game down. If it is too heavy, Floppy says so.
- ✅ **Help when you are stuck.** A guide kept on the card first. Nothing is sent without your OK.
- 🔨 **Play a translation without touching the game.** The translated or modified version stands next to the original, with its own saves.<br>*Already there:* cartridge consoles, DS and Neo Geo (`.neo`), with the `.bps`, `.ups` and `.ips` formats; the translated version has its own achievements. DS and Neo Geo were tested on the console with test patches on free homebrew games. *Still to do:* a test with real DS and Neo Geo translations.
- 🔨 **Settings ready for each game.** Demanding games start with the right settings. Your choice always comes first.<br>*Already there:* starting settings for PSP. *Still to do:* settings for each game, with a “Tuned for this game” label.
- 🔨 **Achievements in disc games.** PlayStation first, then PSP, DS and Dreamcast.<br>*Already there:* PlayStation, PSP, DS and Dreamcast games; one PSP achievement earned in play on the console. *Still to do:* sending to the site with a real account.

</details>

<details>
<summary><b>Boxes, discs and labels</b> · ✅ 7</summary>

- ✅ **Discs at their real size.** The PlayStation disc and the UMD keep their size as they go into the slot.
- ✅ **Turn the box around.** See a game’s spine, back and manual.
- ✅ **A living box back.** Your team, your badges and your play time, read from your save. To start with: Pokémon Red, Blue, Yellow, Gold and Silver, in English.
- ✅ **A clear PlayStation case.** A crystal case with its hinge and a larger cover.
- ✅ **Customize the cartridge.** Tint, clear plastic, glitter and shine, with a way back to the original.
- ✅ **Sharper pictures.** Cartridge labels keep their detail at screen size, and PlayStation and Dreamcast covers are cropped one by one.
- ✅ **More choice for pictures.** Choose where a game’s picture comes from, with its region. What you picked by hand is kept.

</details>

<details open>
<summary><b>New consoles and new games</b> · ✅ 3 · 🔨 2 · 📝 1</summary>

- ✅ **Know what your console can play.** Accepted formats and the files to add, console by console.
- ✅ **Play Nintendo DS on a single screen.** Both screens fit on the console’s own, and L2 switches them. Without a touch screen, a stick moves an arrow and R2 touches. On a console with two sticks, some games made for the stylus, like Zelda Phantom Hourglass, play with the stick. Games with several languages follow Floppy’s.
- ✅ **The real names of Neo Geo games.** The shelf shows “Blazing Star” instead of the file name `BLAZSTAR`. The file itself does not change.
- 🔨 **PC games and indie games.** Games brought to the console, with a return to the shelf when you quit them.<br>*Already there:* the PortMaster shelf and two games, and a shelf for TIC-80 games, tested on the console. *Still to do:* adventure games and other small fantasy consoles.
- 🔨 **Add Dreamcast on H700.** Integrate the Nodosumi libretro core, launch games from the shelf, and validate controls, saves, and performance on RG34XX SP.<br>*Already there:* the Nodosumi core, the shelf, games in their case, a memory card kept for each game, and three games tested in play at 59 frames per second, saves included. The sound gaps during loading are shorter, and nearly all of what remains falls while the game is silent. *Still to do:* a gap of about 0.1 second when a Crazy Taxi race starts, and a listening test on the console’s speaker.
- 📝 **Measure the 3D consoles.** Try the 3D consoles of the late 90s, and keep only the games that run well.

</details>

<details open>
<summary><b>Picture, sound and comfort</b> · ✅ 6 · 🔨 2 · 📝 1</summary>

- ✅ **Picture profiles.** Screen grid, colors, evening light and frame, for a console or for a single game.
- ✅ **Old TV and see-through pixels.** Two new picture looks to pick while paused, in three strengths.
- ✅ **Your themes and frames.** Drop in your own colors and frames from the web page.
- ✅ **Set the mood.** Colors, cartridge sounds and shelf music, each with its own volume.
- ✅ **A preview before you play.** A short video or a few pictures on the game’s page.
- ✅ **Listen to your music.** A music player with pixel cassettes: the tracks on your card, even with the lid closed.
- 🔨 **Easier to read.** Large text, stronger contrast and fewer animations.<br>*Already there:* larger text, stronger contrast and reduced motion, on every screen we found. *Still to do:* trying them on a square screen.
- 🔨 **A “TV” screensaver.** When idle, the shelf turns into a small silent TV, without draining the battery.<br>*Already there:* the small TV, off by default in settings. *Still to do:* measuring battery use on device.
- 📝 **Floppy in more languages.** On top of French and English, depending on what people ask for.

</details>

<details open>
<summary><b>Playing together</b> · ✅ 2 · 🔨 4 · 📝 1</summary>

- ✅ **Protected linked games.** Each player’s save is copied and checked. If the link drops, Floppy tells you.
- ✅ **Your phone as a controller.** Player 2 plays from their browser, with nothing to install.
- 🔨 **Several controllers.** Connect controllers and choose who is player 1. NES first.<br>*Already there:* connecting a controller and picking who is player 1. *Still to do:* a test with real controllers.
- 🔨 **Two players, a console each.** On NES, Super Nintendo and Neo Geo.<br>*Already there:* the two-player game, over the same link as Game Boy. *Still to do:* a test with a real game, on two consoles.
- 🔨 **Play with a computer.** A GBA game between Floppy and RetroArch, on the same Wi-Fi.<br>*Already there:* Floppy joins a game hosted by RetroArch, or hosts its own. *Still to do:* a test with a real RetroArch.
- 📝 **Link two consoles with a cable.** Over USB-C, if the model allows it. Wi-Fi stays available.
- 🔨 **Invite a friend who is far away.** A GBA game with a friend who is not at your place.<br>*Already there:* Floppy joins your friend’s private address, written in a file on the card; it takes a private network between your two homes. *Still to do:* a test with a real friend far away.

</details>

<details open>
<summary><b>The console and its accessories</b> · ✅ 3 · 🔨 8 · 📝 1</summary>

- ✅ **A report for when you need help.** Download it from the web page, with no password or account name in it.
- ✅ **Sleep that recovers.** If sleep gets stuck, the screen, sound and Wi-Fi come back by themselves.
- ✅ **A finer kids mode.** A parent ticks the allowed games one by one, and the settings are protected.
- 🔨 **An easier first start.** Language, time, Wi-Fi and adding games, step by step.<br>*Already there:* Wi-Fi and adding games are offered after the clock. *Still to do:* a full test on device.
- 🔨 **Startup and battery.** Measure both, then start faster and last longer.<br>*Already there:* startup is measured: 3.6 seconds from kernel to shelf. *Still to do:* measure the battery, unplugged, then improve.
- 🔨 **Bluetooth headphones.** Connect them, find them again, and go back to the speaker when they turn off.<br>*Already there:* finding headphones, pairing them, finding them again and going back to the speaker. *Still to do:* trying it with real headphones.
- 🔨 **Buttons and rumble for each game.** Choose the buttons and the rumble for one game or a whole console.<br>*Already there:* buttons and rumble for each game or console, put back in one press. *Still to do:* feeling the rumble with the console in hand.
- 🔨 **Play on the TV.** Check picture, sound and controllers, model by model.<br>*Already there:* picture, sound and controller on the TV, for the RG34XX SP. *Still to do:* trying it on a real TV, then on the other models.
- 🔨 **TV mode when you plug in.** Plug in and the text grows and the sound moves to the TV. Unplug and it all comes back.<br>*Already there:* moving to the TV when you plug in, and back by itself. *Still to do:* trying it on a real TV.
- 🔨 **Guide and map on the second screen.** On a console with two screens: the guide, the game’s map and a bookmark.<br>*Already there:* the guide, maps, chapters and a bookmark on the bottom screen. *Still to do:* trying it on a console with two screens.
- 🔨 **Try test versions.** For the curious, with a way back to the stable version.<br>*Already there:* a setting offers the test versions, and turning it off brings you back to the stable one, with your settings copied first. *Still to do:* publish a first test version.
- 📝 **Reliable sleep and resume.** Close the lid, open it and carry on, checked model by model.

</details>
<!-- roadmap:end -->

<a id="whats-new"></a>

## In the works

> [!IMPORTANT]
> **Nothing in this section is in version 3.0.4, the one you download.** The code is public, on the
> [console-build](https://github.com/Mikasway/floppy/tree/console-build) branch, but it is not in any published version.

### Three scenes and their boot screens

Castlevania, The Legend of Zelda and Mario each have a shelf wallpaper and a matching boot screen with
the official logo. All three are installed and tested on our test RG34XX SP. When the series is
ticked in [Auto Collections](#auto-collections), its shelf picks up that wallpaper by itself.

The three boot screens:

<table>
<tr><td width="33%" align="center" valign="top"><img src=".github/resources/pixel/boot-castlevania.png" alt="Floppy logo in front of an abbey under the moon" width="240"><br>Castlevania</td><td width="33%" align="center" valign="top"><img src=".github/resources/pixel/boot-zelda.png" alt="Floppy logo in a forest with mossy ruins" width="240"><br>The Legend of Zelda</td><td width="33%" align="center" valign="top"><img src=".github/resources/pixel/boot-mario.png" alt="Floppy logo above a bridge and hills in pixel art" width="240"><br>Mario</td></tr>
</table>

### Auto Collections

One shelf per series, in release order, and one for the games you have finished.

<details>
<summary><b>How it works</b></summary>

*Settings > Shelf > Auto Collections*

Tick what you want on the wall: **Completed**, for your finished games, and every series you have at
least two games of (*The Legend of Zelda*, *Final Fantasy*…). Floppy works out the series from the file
name and sorts its games by release date. At the top of the shelf, a frame shows the series name, with
an emblem for the best known ones.

Ticked shelves come right after Favorites: from there, **L2 / R2** move from one to the next. A
`Wallpapers/Collections/<name>.png` picture is used as the wallpaper of the shelf with that name.

The collections you make by hand are coming back: one text file each in `Collections/`, with its own
shelf right after Favorites. Those left by version 3.0.4 show up again as they were. Only the old
collection of finished games is left aside: the **Completed** shelf has taken its place, ticked for
you if you already had finished games.

</details>

### Hide games or a shelf

Put away what you no longer want to see, without erasing anything from the card.

<details>
<summary><b>The buttons</b></summary>

*Hold SELECT*

Hold **SELECT** on a console’s shelf or in Favorites: the game in front of you is ticked. Tick or untick
the others with **A** (*PICK* / *DROP*), then press **SELECT** (*VISIBLE*).

| Button | Action |
|---|---|
| **X** | hide the ticked games. ROMs and saves stay on the card |
| **Y** | show them again |
| **START** | hide the shelf of the console you are on, or show it again |
| **B** | leave (*BACK*) |

</details>

### Better protected saves

The old save is copied before it is replaced, and the new one waits in a safe place when the card refuses to
write.

<details>
<summary><b>The four protections</b></summary>

- **A copy first.** Before an upload from the web page, a sync or loading an old state replaces a save,
  the previous one is kept in `Backups/`. For a Game Boy, Game Boy Color or GBA game, its entry
  on the web page shows those copies, and *Restore this copy* puts back the one you pick. On the console,
  *Settings > System > Kept Copies* puts a copy back for every console, including PSP, PC games and Neo Geo.
- **A card that refuses to write.** The save waits in a safe place outside the games volume, and comes
  back as soon as the card accepts it, even after a power off. The alarm names the file and the cause
  (*card full*, for example), or says *don’t turn off* if the save could not be put there.
- **A state loaded by mistake.** Where you were just before loading stays on the card until the next load. Find it in
  *In-game menu > States*, titled *Before Load*. PPSSPP keeps its own states.
- **A linked game.** The save is copied to `Backups/link/` at the start, then checked every 5 seconds.
  If the link drops, Floppy tells you. *Your save is safe* only shows once the card has been read back.

</details>

### Safer web access

Gamebit, the console’s web page, is already in 3.0.4. The improvements below are not.

<details>
<summary><b>Uploads, copies, PIN and diagnostic</b></summary>

- The page is in French if your browser is, and in English otherwise.
- An interrupted game upload picks up where it stopped, as long as Gamebit stays open.
- Free space is shown, and an upload that is too big is refused before it starts.
- If something is refused, the page tells you why: card full, file too big, game open on the console…
- After 5 wrong PINs, the device is locked out. Reopen Gamebit to get a new PIN.
- *Tools > Diagnostic* downloads a report to read over, then attach when you ask for help. It names
  games, never a password, an account name or a Wi-Fi network name.

</details>

### The moving bag

Changing cards or consoles? Your saves, lists and settings fit in one file.

<details>
<summary><b>What goes in it, and how to use it</b></summary>

On the Gamebit page, *Tools > Moving bag*

*Pack the bag* downloads one file with your saves, favorites, finished games, history and settings. On the
other card, *Unpack a bag* first shows what will change, and waits for your OK. A save that is about to be
replaced is copied first, and your favorites and finished games are added to the ones already there.

Games are copied separately. Save states, Wi-Fi, accounts and RetroAchievements stay out of the bag.

</details>

### Games sent from RomM

If you keep your games on your own RomM server, send them to the console over Wi-Fi: they arrive on the
shelf.

<details>
<summary><b>Pairing, and what it takes</b></summary>

*Settings > Tools > RomM*

Enter your server’s address, then choose *Pair*. It takes RomM 5.4 or newer. It works for the ten consoles
of 3.0.4 and for Neo Geo, with one file per game for now: a PlayStation game made of a `.cue` or an `.m3u`
still has to be copied by hand. Floppy checks that there is enough room on the card.

</details>

### RetroAchievements

Earn achievements in your cartridge games.

<details>
<summary><b>Signing in, and which consoles</b></summary>

*Settings > Tools > RetroAchievements*

Sign in on the console with your RetroAchievements account and turn Wi-Fi on. Achievements pop up while
you play, and *Achievements* in the in-game menu lists the game’s. It works on Game Boy, Game Boy Color,
GBA, NES, Super Nintendo, Mega Drive, Master System, Game Gear and Neo Geo, not on PlayStation or PSP.

</details>

### Clearer screens

One bar everywhere, and messages that tell you what to do.

<details>
<summary><b>Button hints, empty shelves, missing files, trophies</b></summary>

- The slot bar becomes the same everywhere, instead of one faceplate per console, with short button hints (*BACK*, *PICK*, *DROP*…), and no text
  runs off the screen any more, with or without Pixel Mode.
- An empty shelf tells you what to do: where to copy games, or how to bring hidden ones back.
- A game that cannot start tells you which file is missing and which folder it goes in: a BIOS, the
  file a `.cue` points to or the first disc of an `.m3u`.
- With a RetroAchievements account (*Settings > Tools*), a trophy counter at the top right of the shelf
  shows the selected game’s achievements.
- In Pixel Mode, buttons, messages, icons and titles are all drawn in pixel art, with nothing smoothed. The
  line you are on in a menu turns gold, the same gold as the finished check mark.
- At 10% battery or less, a small red battery blinks in the corner of the game.

</details>

### Floppy’s PSP menu

If you turn it on, a Floppy panel takes the place of PPSSPP’s menu on the **MENU** button. In 3.0.4, **MENU**
always opens PPSSPP’s menu.

<details>
<summary><b>See the prototype</b></summary>

The prototype, on standalone PPSSPP 1.20.4, has been tested on an RG34XX SP. **MENU** opens Floppy’s
panel, **Resume** takes you back to the game and **Eject** returns to the selected UMD. The panel
follows PPSSPP’s language: in French, as in the picture, they read *Reprendre* and *Éjecter*. You can also
save or load a state there, and open the full PPSSPP menu. This menu is still opt-in. To try it, create
an empty file named `Config/psp-pause-menu` on the card.

<p align="center"><img src=".github/resources/pixel/psp-menu.png" alt="Floppy’s PSP menu on an RG34XX SP, in French, with Resume and Eject" width="360"></p>

The picture shows the first test, with two buttons.

</details>

### Neo Geo

An eleventh console, with its own cartridge.

<details>
<summary><b>Games, BIOS files and emulators</b></summary>

Put your games in `Games/NEOGEO/`. Floppy picks the core from the format.

- **FinalBurn Neo** for `.zip` romsets. Keep the original file name (`mslug.zip`, for example) and use a
  romset that matches your version of the core. Put the `neogeo.zip` BIOS in `BIOS/fbneo/`, unless your
  romset already includes it. Install a Linux ARM64 core that works with your BaseOS as
  `Cores/fbneo_libretro.so`, at the root of Floppy. The `Cores/` folder is kept across updates.
  [FinalBurn Neo documentation](https://docs.libretro.com/library/fbneo/) · [Linux ARM64 builds published by Libretro](https://buildbot.libretro.com/nightly/linux/aarch64/latest/)
- **Geolith** for `.neo` cartridges. Put `aes.zip` or `neogeo.zip` in `BIOS/`. Floppy prefers the AES if
  both BIOS files are there. In MVS mode, **SELECT** adds a credit. If a cartridge and a romset have the
  same name, Floppy keeps the `.neo` one. Rename the cartridge to show both.
  [Geolith documentation](https://docs.libretro.com/library/geolith/)
- **BIOS, region and cheats.** *Settings > Gameplay* lets you choose the Neo Geo BIOS (AES, MVS or Universe
  BIOS, if it is on your card) and the region. *Fetch Missing Art* also gets cheats for FinalBurn Neo games.

</details>

### A first PC game

PC games brought to the console get their own shelf, **PortMaster**. For now it knows one game: Blobby
Volley 2.

<details>
<summary><b>How it looks, and what it takes</b></summary>

The game stands on the shelf in a CD case. When you start it, the case opens and the disc slides into the
slot; when you quit, you are back on the shelf. The volume buttons work while you play, and the game’s
settings are kept.

It takes BaseOS 1.6.0 or newer. The game’s files do not come with Floppy: they go in `Games/PORTS/`.

</details>

### And also

- **One game is enough.** With a single game on the card, Floppy opens on the shelf, with Wi-Fi and Settings
  within reach, and **A** starts the game.
- **Zipped games.** Game Boy, Game Boy Color, GBA, NES, Super Nintendo, Mega Drive, Master System and Game Gear
  games can stay in their `.zip`.
- **A screen for each game.** *Settings > Screen > This game’s screen* keeps a filter for that game alone, and
  its own picture size on most consoles.
- **Snappier buttons.** *Settings > Gameplay > Preemptive Frames* makes a cartridge game react one or two frames
  sooner. It is off by default.
- **Labels.** Floppy looks for real scanned labels in its own set first, and Neo Geo games get theirs too.
- **Sync.** If a console cannot read its favorites or finished games, sync leaves that list alone instead of
  emptying it on the other one. A sync that was cut short is no longer shown as done.
- **Favorites and finished games.** One damaged line in the file no longer empties the whole list.
- **Updates.** After three failed starts of a new version, the previous one comes back by itself. This
  protection starts with the update after the one that brings it.
- **NES.** Nestopia becomes the default emulator, and START lets you pick the emulator for each game. A game
  that already has save states on FCEUmm stays on it.
- **PlayStation.** A multi-disc game shows up once, under the name of its `.m3u`, placed in the same folder as
  the discs.
- **PSP.** Standalone PPSSPP 1.20.4, built for Floppy, replaces Anbernic’s. On the shelf, the disc fills its UMD
  shell and keeps its full size when you insert it, just like PS1 discs.
- **PSP in your language.** PPSSPP and Floppy’s PSP panel follow the language you chose in Floppy, French or
  English.
- **Two saves for one game.** When it was played on two consoles, Floppy asks which save to play and keeps the other.
- **Kept copies.** *Settings > System > Kept Copies* puts an older save of a game back, right from the console. For PSP, PC games and Neo Geo, all the files of a save come back together (except a PSP game in `.chd`).
- **Search.** The first line of Settings finds a game by its title, on every console.
- **A random game.** Hold **B** on the shelf: it glides to a game, and **A** starts it.
- **Sorting.** *Settings > Shelf > Sort By* puts the games you played last, the longest, or added last to the card, at the front.
- **Check Games.** *Settings > System > Check Games* lists missing, empty or damaged files, and where to put them back.
- **Notes.** Write notes about a game from the in-game menu (*More > Notes*) or from *Settings > System > Notes*.
- **Booklet.** Put the pages of a game’s booklet as pictures in `Guides/<console>/<game>/`: you read it page by page, with a zoom, in game (*More > Booklet*) or from *Settings > System > Booklet*, and it opens again at the page you left.
- **Translations and modified versions.** A `.bps`, `.ups` or `.ips` file adds a second cartridge next to the
  original, which is never changed. It works on cartridge consoles, except Neo Geo. The translated version has its own RetroAchievements, when the service knows it.
- **In-game menu.** The same five lines on every console, except PSP and PC games: Resume, Save, Load, More and Eject.
- **RomM.** A game’s save goes to your server after you play and comes back on your other consoles. A download that
  was cut short picks up where it stopped. It also works for Famicom Disk System games, Neo Geo games (`.zip` and `.neo`) and PSP. The point where you left a game travels with its save, between consoles that have the same emulator.

## Thank you

> **Thank you to [@RetroGameCorps](https://www.youtube.com/@RetroGameCorps) and
> [@TechDweeb](https://www.youtube.com/@TechDweeb).** Your videos are what got me into retro gaming.
> Floppy has a nod to each of you, with two pixel art wallpapers: Retro Game Corps’ green cutting mat
> and TechDweeb’s wooden desk.
>
> *If you ever give Floppy a try on one of your handhelds, I’d love to hear what you think.*

Thanks to [slot.](https://github.com/slot-cfw/slot) for the original idea: Floppy was built from it.

## Sources and credits

Floppy is made by **[Mikasway](https://github.com/Mikasway)**, with AI assistance: the pixel art, the added
consoles, the menus and the sync. It also builds on the work of a lot of people:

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
  [Nestopia UE](https://github.com/libretro/nestopia) (in the works), [Snes9x](https://github.com/libretro/snes9x),
  [Snes9x 2005](https://github.com/libretro/snes9x2005) (built for the H700),
  [Genesis Plus GX](https://github.com/libretro/Genesis-Plus-GX) (Eke-Eke, Charles MacDonald; built for
  the H700, non-commercial license),
  [PCSX ReARMed](https://github.com/libretro/pcsx_rearmed),
  [PPSSPP](https://github.com/hrydgard/ppsspp) v1.20.4 (built for the H700, with the patch in
  `cores/ppsspp`).
- **[Nodosumi](https://github.com/cloudwithax/nodosumi)** (cloudwithax): libretro core selected for planned Dreamcast support on H700.
- Pictures: the [LaunchBox Games Database](https://gamesdb.launchbox-app.com) (photos of cartridges, discs
  and UMDs) and [libretro-thumbnails](https://github.com/libretro-thumbnails/libretro-thumbnails) (box art
  and title screens). The console downloads the photos, and they remain the property of their authors.
  The labels in this page’s shelf pictures come from [ScreenScraper](https://www.screenscraper.fr), under
  [CC BY-NC-SA 4.0](https://creativecommons.org/licenses/by-nc-sa/4.0/).
- Filters: lcd1x by jdgleaver (based on lcd3x by Gigaherz) and psp_color by hunterk and Pokefan531.
- Pixel Mode font: [Jersey 10](https://github.com/scfried/soft-type-jersey) (The Soft Type Project, SIL OFL
  1.1 license), with its em adjusted to land on the pixel grid; renamed “Floppy Pixel” as the license
  requires.
- Pixel art wallpapers and boot screens: original illustrations for Floppy, generated with ImageGen and
  adapted to the screen’s resolution.

Full license details are in `System/licenses/` in every release. Floppy is an independent project, not
affiliated with the authors of slot. or with Anbernic.

## Development

<details>
<summary><b>Build and publish</b></summary>

- To build and publish a release: `tools/make-release.sh VERSION [BASE]` makes the zip and
  `versions.json`; a `release-vVERSION` branch containing them is published by the *Publish release*
  workflow, then deleted. Before the first release, pass the local base folder or ZIP as the second argument. Also add `release-notes.md` to the release branch.
- To rebuild the label photo lists: push a `cart-labels-*` branch; the *Cart label lists* workflow runs
  `tools/make-cart-labels.py` and adds the lists to it, with sample photos to check the cuts.
- The PPSSPP libretro core is built with `cores/ppsspp/build.sh`.
- See `tools/pixel-art/README.md` for the wallpaper and logo formats.

</details>
