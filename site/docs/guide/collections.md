# Collections

A collection is a shelf of games you pick yourself. It can mix games from any system, PSP games and ports included, and you can have up to 64.

## Adding games

Hold <kbd>Y</kbd> on a game. The list of your collections opens: a tick says the game is in it, and the number counts its games on the card. Press <kbd>A</kbd> to add the game or take it out. The list stays open until you press <kbd>B</kbd>.

A quick tap of <kbd>Y</kbd> still favorites the game.

The last row, New Collection, opens the keyboard. Type a name and press <kbd>START</kbd>: the collection is made with the game already in it.

Games stay in the order you added them, until you change it.

## Changing the order

On the collection's shelf, hold <kbd>SELECT</kbd>: the game in front is in your hand. Left and right move it, <kbd>A</kbd> puts it down and <kbd>B</kbd> puts it back where it was. It takes two games or more.

## Renaming and deleting

On the Collections shelf, or in the list, press <kbd>START</kbd> on a collection. Rename opens the keyboard with its name. Delete asks first, and only takes the shelf away: the games stay on the card, and a copy of the collection's file goes to `Backups/collections/`.

## The Collections shelf

Favorites and all your collections are in one place: the Collections shelf, after Recents. Favorites is the banner at the top, and your collections stand below it, three to a row, by name. Each one shows its cover, or its first games if it has none, and how many of its games are on the card.

| Button | What it does |
|---|---|
| D-pad | Go from one to another |
| <kbd>L2</kbd> / <kbd>R2</kbd> | Previous / next one |
| <kbd>A</kbd> | Open it |
| <kbd>START</kbd> | Rename it, delete it or change its cover |
| <kbd>L1</kbd> / <kbd>R1</kbd> | Go to another shelf |

Opened, a collection is a shelf like any other, with its own view: cartridges, list or grid. Press <kbd>B</kbd> to come back to where you were. Hold <kbd>B</kbd> to get one of its games at random. <kbd>L2</kbd> / <kbd>R2</kbd> go straight to the previous or next collection that has a game.

The last place, New Collection, makes an empty one. Press <kbd>A</kbd> on an empty collection to tick the games that go in it.

slot remembers where you were, on the Collections shelf or in one of them, even after you turn the console off. When you eject a game, you are back in the collection you started it from.

With no favorite and no collection, the shelf isn't there. It comes with the first one.

If you set <kbd>B</kbd> to something else on the shelf, in a shortcut that starts with it for example, a short press still goes back. If <kbd>B</kbd> alone does something else, use <kbd>L1</kbd> then <kbd>R1</kbd>.

## Shelf Mode

Settings → Shelf → Shelf Mode has two choices:

- **All**: every shelf.
- **Collections**: the system shelves are hidden. Recents, Collections and Music stay.

## Kid Mode

Kid Mode set to Shelves doesn't show your collections: Favorites is a shelf of its own there. One collection, or Favorites, can be the child's one shelf. The Collections shelf never opens in Kid Mode.

slot used to make shelves for series and statuses. If one of those was the child's one shelf, that shelf is now empty and Kid Mode stays locked. A parent unlocks it by holding <kbd>START + SELECT + L2 + R2</kbd> while turning the console on, then picks another shelf in Settings.

## On the card

```
Collections/
  Puzzlers.txt     one game per line
Wallpapers/
  Collections/
    Puzzlers.png
```

Each line in a collection file is the system and the file name without its extension, like `gba/Apotris` or `gb/Catrap (USA)`. The shelf shows games in the order they're listed, so you can reorder them on a computer too.

A name has 40 letters at most, and a file 5,000 lines and 1 MB. slot leaves a file it can't read as it is and doesn't show it. The old `Finished Games.txt` (`Jeux terminés.txt` in French) is left alone and not shown either: hold <kbd>X</kbd> to see or change a game's status.

When you rename a game on the web page, or delete it for good, your collections follow. They stay on their card: Sync doesn't copy them.

A collection with a picture in `Wallpapers/Collections/` named after it shows that picture behind its shelf, whatever your Wallpaper setting is. When you rename the collection, rename its picture too.
