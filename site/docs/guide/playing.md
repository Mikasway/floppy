# Playing Games

## Inserting a cart

Tap <kbd>A</kbd> on a cart to insert it. If you've played it before, you pick up right where you left off.

Hold <kbd>A</kbd> to start the game fresh. The game will launch without autoloading your save state.

If you'd rather always start fresh, turn off Resume on Insert in Settings → Gameplay. Resume on Power On decides the same for the game you powered off in.

To restart a game while you're playing it, bind Reset Game in [Shortcuts](controls.md). Pressed it by mistake? Open the menu, pick More and select `Undo Reset` within 30 seconds.

## Ejecting

Hold <kbd>MENU</kbd> to eject the cart and go back to the shelf. 

slot creates a save state on the way out.

## The in-game menu

Tap <kbd>MENU</kbd> while playing. The game pauses behind it.

| Row | Does |
| --- | --- |
| Resume | Back to the game |
| Save | Makes a new [save state](save-states.md) |
| Load | Loads your newest save state |
| More | Everything else, below |
| Eject | Ejects the cart |

These five rows are the same in every game slot plays itself. A row you can't use right now stays in its place with only the outline of its letters: Load, for example, until the game has a save state.

More holds the rest. Some of its rows only show up when the game has something for them.

| Row | Does |
| --- | --- |
| Undo Save, Undo Load, Undo Reset | Takes back what you just did, for 30 seconds |
| States | Opens the [save state switcher](save-states.md) |
| Finished | Marks the game as finished |
| Settings | Screen and Gameplay for the system you're playing, and Controls |
| Guide | Opens the [game guide](game-guides.md) |
| Booklet | Opens the game's [booklet](game-guides.md#booklets), its pages as pictures |
| Notes | Your [notes](#notes) on the game |
| Cheats | Turns the game's cheats on and off |
| Disc | Swaps the disc of a game that has several |
| Screenshots | Opens the [screenshot gallery](screenshots.md) |
| Achievements | Lists the game's achievements |

## Achievements

Sign in under Settings → Tools → RetroAchievements, then leave the console on the shelf with Wi-Fi on: slot prepares your games one by one, and picks up where it stopped. After that, achievements unlock offline and are sent when you're back online.

They work for Game Boy, Game Boy Color, Game Boy Advance, NES, Super Nintendo, Mega Drive, Master System, Game Gear, Neo Geo and PlayStation. PlayStation discs can be `.chd`, `.cue` or, for a game on several discs, `.m3u`; changing disc keeps the achievements going. A `.pbp` has none: RetroAchievements can't identify it.

## Notes

Pick More → Notes in the in-game menu to write down a code or what to do next. The game stays paused.

- <kbd>A</kbd> on Add a Note opens the keyboard. <kbd>START</kbd> keeps the note, <kbd>Y</kbd> drops it. A note holds up to 80 characters.
- <kbd>A</kbd> on a note changes it. Empty it and press <kbd>START</kbd> to delete it.
- If you close the lid or power off while typing, what you typed is kept.

Notes are plain text in `Notes/<system>/<game>.txt`, one note per line, newest first. You can write them on a computer too, up to 64 KB. A line longer than 80 characters shows on the console, but you can only change it on the computer.

On the shelf, Settings → System → Notes opens the same notes for the game in front. That's the way in for PSP games and ports, which have no Notes row while you play. In a game, the row is off during link play.

Linked consoles share notes and statuses. When you wrote notes for the same game on two consoles, both keep all of them. Deleting the file itself on a computer deletes nothing elsewhere: it comes back at the next sync.

They also share the games and shelves you hid, and your play time. A game you hide or show again on one console follows on the others. While Kid Mode is on, a console keeps its own hidden games and changes none elsewhere. For play time, each game keeps the longest time and the latest date of the two consoles. If you play the same game on two consoles between two syncs, only the longer time counts: the two are not added up.

## Picking an emulator

GBA games can use [mGBA](https://mgba.io) or [gpSP](https://github.com/libretro/gpsp). Game Boy and Game Boy Color games can use [Gambatte](https://github.com/libretro/gambatte-libretro) or mGBA. Gambatte is the default on new cards.

On the shelf, press <kbd>START</kbd> on a GBA, GBC or GB cart. It opens to show the circuit board with a chip in one of two sockets. <kbd>Left</kbd> puts it on mGBA, <kbd>Right</kbd> on gpSP or gambatte (GB/C Only). <kbd>A</kbd> saves your choice, <kbd>B</kbd> backs out.

slot remembers the choice per game.

Which should you use?

- mGBA is more accurate but at the expense of using more resources.
- gpSP is faster but less accurate. It's also the one that does the wireless adapter for Pokémon trading. See [Linking Up](linking.md).
- gambatte is extremely popular and accurate for GB/C. Link play is currently not supported in gambatte.

!!! warning "Save states belong to a core"

    If you switch cores, you won't be able to use your existing save states. They will be avaliable when you switch back. 
    
    Your battery save is shared, so in-game saves carry over.

## Battery saves

Games that save on the cart write to `Saves/`.

## Rumble

Games with a rumble pak rumble. Turn it off in Settings → Gameplay if you'd rather they didn't.

Pokémon Pinball: Ruby & Sapphire still needs rumble turned on in the game's own options.

## BIOS

slot doesn't need any BIOS files. If you have your own, drop them into `BIOS/` and you'll get the real boot animation
when a game starts.

- `gba_bios.bin`
- `gbc_bios.bin`
- `gb_bios.bin`

If you link with mGBA, both devices need the same BIOS setup. See [Linking Up](linking.md).
