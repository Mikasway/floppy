# Settings Explained

Tap <kbd>MENU</kbd> on the shelf to open settings. 

All settings save as soon as you change an option.

## Shelf

| Setting | Choices | Default | Does |
| --- | --- | --- | --- |
| Theme | Dark, Light | Dark | The look of the shelf and menus |
| Wallpaper | None, Random, Per Shelf, any file in `Wallpapers/` | Slot | What's behind the shelf |
| Wallpaper Tint | Off, 25%, 45%, 65% | Off | Darkens the wallpaper so carts stand out. Hidden for None |
| Shelf Mode | All, Collections | All | Collections hides the system shelves and keeps your [collections](collections.md) |
| Sort By | Name, Last Played, Play Time, Recently Added | Name | The order of the games on each shelf. The ones you never played, or that were on the card before slot kept the list, follow by name |
| Shelf View | Cartridges, List, Grid | Cartridges | How the shelf you're on is shown, see [List and grid views](shelf.md#list-and-grid-views). Each shelf keeps its own. Hidden on the Music shelf |
| Mystery Box | | | Starts a game you never played. After five minutes, keep it or go on to the next |
| Recents | Show, Hide | Hide | A shelf of your last 10 games |
| Game Titles | Show, Hide | Hide | Shows the name of the cart you're on |
| Kid Mode | Off, One Shelf, Shelves | Off | Locks slot so a kid can only pick a game and play it, see [Kid Mode](#kid-mode) |
| Kid Shelf | All Games, Kid Games, any shelf | All Games | The one shelf a kid sees.<br>Only shows for One Shelf |
| Choose Games | | | The games a kid has, picked one by one.<br>Only shows for Kid Games |

Random picks a different wallpaper each boot.

The `Per Shelf` option gives each shelf its own wallpaper, see [Wallpapers](customizing.md#wallpapers).

### Kid Mode

Kid Mode lets them have fun retro gaming without the fear of messing up any settings.

When kid mode is enabled a teddy bear will appear in the status bar.

- **One Shelf** shows a single shelf. Pick it with Kid Shelf: All Games puts every game on one shelf, in the order Sort By gives, or
  choose one of your shelves or collections. Kid Games shows only the games you pick, see [below](#kid-games).
- **Shelves** keeps the shelves you have now, and L1, R1, L2 and R2 still move between them.

On the shelf, the menu, favoriting, collections, the core picker and Cart Studio are all disabled. 

In a game, a tap of menu saves and goes back to the shelf. L2 and R2 turn the brightness down and up. Rewind, fast forward, save states, screenshots and every shortcut are disabled. Volume, power and the lid work as usual.

To disable kid mode, hold <kbd>START + SELECT + L2 + R2</kbd> while turning the device on. Kid Mode
is off until the next restart, so you can change settings or turn it off for good. Restart without the buttons and it
locks again.

A slot device in Kid Mode can still link up with other slot devices, see [Linking with Kid Mode](linking.md#linking-with-kid-mode).

#### Kid Games

Set Kid Shelf to Kid Games, then open Choose Games under it. <kbd>A</kbd> ticks a game or takes it out, left and right go to the next letter, and <kbd>L1</kbd> / <kbd>R1</kbd> jump six rows. The kid has the ticked games and no other: an invite to link can't start one you didn't pick. With no game ticked, the shelf stays closed.

The list is the collection `Kid Games`, so you can also fill it by holding <kbd>Y</kbd> on a game, or from Gamebit. Keep its name: under another one, Kid Games is empty. There is one list for the console.

## Gameplay

| Setting | Choices | Default | Does |
| --- | --- | --- | --- |
| Game Language | Same as Floppy, Français, English, Deutsch, Español, Italiano | Same as Floppy | The language Nintendo DS, PSP and Dreamcast games find their console set to. Only a game that has several and follows its console changes. A game resumed where you left it, or from a state, keeps the one it was in: hold <kbd>A</kbd> on the shelf to start it afresh. The other consoles had no such setting |
| Fast Forward | Off, 1.5x, 2x, 3x, 4x, 6x | 6x | The top speed when fast-forwarding |
| Fast Forward Sound | On, Off | Off | Sound while fast-forwarding |
| Rewind | On, Off | On | Hold <kbd>L2</kbd> to go back |
| Rumble | On, Off | On | For games with a rumble pak |
| Left Stick as D-Pad | On, Off | On | Only on devices with a left stick |
| Resume on Insert | On, Off | On | Inserting a cart picks up where you left off |
| Resume on Power On | On, Off | On | Powering on mid-game picks up where you left off |

## Controls

See [Controls](controls.md).

## Screen

### General

| Setting | Choices | Default |
| --- | --- | --- |
| Brightness | 0 to 9 | 5 |
| Blue Light | Off, 1 to 9 | Off |
| Saturation | Off, 1 to 9 | Off |
| Contrast | Off, 1 to 9 | Off |

### Game Boy Advance, Game Boy Color and Game Boy

Each system has its own page.

| Setting | Choices | Default |
| --- | --- | --- |
| Shader | GBA: Off, LCD, Grid, Dot, Shimmerless (4:3 devices only). GB and GBC: Off, LCD, Grid, Simpletex, Shimmerless | Grid on GBA, Simpletex on GB and GBC |
| Overlay | Off, your own. Only shows when you have one | Off |
| Color Correction | On, Off | Off |
| Frame Blending | Off, Mix, Ghosting | Off |
| Palette | Game Boy only. Auto, then 48 palettes | Auto |
| Bezel | None, Default, AGS-102, your own | AGS-102 on 640×480 devices, None elsewhere |
| Scale | GBA: Fit, Integer, Full Screen. GB and GBC: SP Screen, Integer, Fit | Fit on GBA, SP Screen on GB and GBC |
| Stretch | GB and GBC only. Classic, Full Screen | Classic |

See [The Screen](screen.md) for what Overlay, Scale, Stretch, Frame Blending, Saturation and Contrast do.

## Tools

| Setting | Does |
| --- | --- |
| Gamebit | See [Gamebit](gamebit.md) |
| RomM | Pairs slot with your RomM server. Games you send from RomM install by themselves, and their saves go to the server after you play, then to your other consoles. When two consoles played the same game, the later save is kept and the other stays on the card, in the copies of the game. For a game already on the card, send it from RomM once: when the file there has the same name and size, nothing is downloaded and its save is shared too. This does not work for a game that is zipped on the server. Famicom disks, Neo Geo and PSP games share their saves too, but not a PSP game in `.chd`, nor two with the same disc number; ports do not. The folders of a PSP game travel together. The point where you left a game goes with its save: another console adds it to the states of the game, unless its save is a different one, its core is another version, or the game already has ten states. PSP games do not send that point. A console paired before saves were sent must disconnect and pair again |
| Fetch Missing Art | Downloads labels for carts that have none, and the box of PlayStation and Dreamcast games |

All three need Wi-Fi.

## System

| Setting | Choices | Default | Does |
| --- | --- | --- | --- |
| Wi-Fi | | | Turns Wi-Fi on or off and picks a network |
| Date & Time | | | Sets the clock, your city and 12 or 24-hour time |
| Nickname | Up to 29 letters | The device's name | The name other players see when you host a link, and the one your other consoles see when they sync |
| Lid Power Off | 1, 3, 5, 10, 15, 30 min | 3 min | How long slot sleeps before powering off |
| Battery Display | Both, Icon, Percentage | Both | Whether the battery shows as an icon, a percentage or both |
| Notes | | | Your [notes](playing.md#notes) on the game in front, for every game |
| Box | | | The [box](game-guides.md#boxes) of the game in front, when it has a picture |
| Preview | | | What the game in front [looks like](game-guides.md#previews), when it has pictures or screenshots |
| Guide | | | The [text guide](game-guides.md) of the game in front, when it has one |
| Booklet | | | The [booklet](game-guides.md#booklets) of the game in front, when it has one |
| Kept Copies | | | Lists the older saves of the game in front, and puts one back. The save it replaces is kept. See [Kept copies](#kept-copies) |
| Check for Updates | | | Downloads and installs a new version of slot |
| About | | | Your device's sticker, with the version of slot and more. Press <kbd>X</kbd> to restart |

### Kept copies

Before slot replaces a save (a sync, an upload from the web page, a linked game…), it keeps a copy in `Backups/`. **Kept Copies** lists those of the game in front of you.

It also keeps one before the first time you play a game each day, listed as **Before playing**, unless the save hasn't changed since its last copy. The last 10 of these are kept for each game, in `Backups/play/`. The game never waits more than 2 seconds for it: a save too big to be copied in that time, or one on a full card, is not copied.

The save of a PSP game, a port or a Neo Geo game is several files. They are kept and put back all together, or not at all: the last 5 copies of each game, up to 64 MB in all, in `Backups/whole/`. Only copies made since this version are listed. If the save itself is over 64 MB, only the files that get replaced are kept, one by one, and they are not listed.

For a PSP game in `.chd`, slot can't tell which saves are its own, so nothing is listed. `.iso`, `.cso` and `.pbp` work.

## The in-game menu

Tap <kbd>MENU</kbd> while playing for Resume, Save, Load, More and Eject. Settings is in More. See [Playing Games](playing.md#the-in-game-menu).

Settings while in-game has the Screen and Gameplay pages for the system you're playing, and the In-Game controls. Shortcuts and shelf keys can only be customized from settings accessed from the shelf.
