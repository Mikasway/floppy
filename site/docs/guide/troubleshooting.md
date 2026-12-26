# Troubleshooting

## A game is missing from the shelf

- Is it unzipped? slot doesn't read `.zip` or `.7z`.
- Is it right in `Games/GBA`, `Games/GB` or `Games/GBC`, and not in a nested directory?
- Did slot boot since you added it? Restart from Settings → System → About.
- Does it end in `.gba`, `.gb` or `.gbc`? GBA games only show up in `Games/GBA`.

## My save / save state is missing

You probably renamed the game. Saves, states and labels follow the file name, so rename the matching files in `Saves/` and `States/` too.

If you switched a GBA game to the other emulator, your save states are still there. They are tied to the emulator that created them and show up again when you switch back. See [Save States](save-states.md).

## The Read-Only Red Alarm

The red alarm means slot couldn't write to your SD card. 

Your progress isn't being saved while it's up.

| It says | Do this |
| --- | --- |
| Can't write to SD card | Something went wrong with the card. |
| Press SELECT + START to repair | slot can try to fix it. It checks the card and restarts. If this fails try plugging it into your computer and use the repair function. |
| Charge the battery to repair | The repair needs 20% battery, or the charger plugged in. |

The last line names the save that isn't on the card, and why. When there are several, each shows for 4 seconds. If it says "don't turn off", leave the console on until the alarm goes: that save is nowhere else yet. If it says "card removed", put the card back.

While a save is nowhere else, slot doesn't stop right away. Turning the console off, restarting it, repairing the card, installing an update or starting a PSP or PC game first shows "A game is not saved". Do it again within 10 seconds to go on anyway: that save is then lost.

A save state the card refuses says "State not saved yet". slot keeps up to 3 of them in memory and tries again every 10 seconds, until it says "State Saved". Turning the console off before that loses them.

Sync Now waits until every save is on the card, and says "Sync waits for the card" meanwhile.

If it keeps coming back, the card might be on its way out and you should back up your `Saves/` and `States/` while you can.

## "This game can't be saved"

PSP games and ports write their saves on the card themselves. When it has less than 1 MB left, or is read only, slot tells you before the game starts. Free some space, or press <kbd>A</kbd> again to play anyway.

If the card stopped taking writes during the game, "A save is missing" shows when you're back on the shelf, with the game and the reason. The settings a port couldn't save wait in the console and are used at its next start. They're gone if you turn the console off first.

## A label didn't change

slot spots a new label with the same name and redraws it. If it still looks wrong, check the name matches the game exactly and restart.
