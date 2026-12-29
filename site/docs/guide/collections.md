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

In the list, press <kbd>START</kbd> on a collection. Rename opens the keyboard with its name. Delete asks first, and only takes the shelf away: the games stay on the card, and a copy of the collection's file goes to `Backups/collections/`.

## Browsing

Collections stack up behind Favorites, by name. On the Favorites shelf, press <kbd>R2</kbd> for the next collection and <kbd>L2</kbd> for the previous one. The stack wraps around.

slot remembers which collection you were looking at. Switch away with <kbd>L1</kbd> / <kbd>R1</kbd> and come back, or power off, and you land on the same one.

A collection with no game on the card has no shelf, but it stays in the list. If you have no favorites, your first collection takes the Favorites spot.

## Shelf Mode

Settings → Shelf → Shelf Mode has two choices:

- **All**: the system shelves as usual, with your collections stacked behind Favorites.
- **Collections**: the system shelves are hidden and each collection gets its own spot in the <kbd>L1</kbd> / <kbd>R1</kbd> row, after Recents and Favorites. <kbd>L2</kbd> / <kbd>R2</kbd> do nothing.

## Kid Mode

Kid Mode set to Shelves doesn't show your collections. One of them can be the child's one shelf.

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
