# Game Guides

## Adding a guide

Put a `.txt` file in the `Guides/` folder for the system, named the same as the game:

| Game                    | Guide                    |
|-------------------------|--------------------------|
| `Games/GBA/Pokemon Emerald.gba` | `Guides/GBA/Pokemon Emerald.txt` |

The file is plain text, in UTF-8 or Windows-1252, up to 4 MB. slot says so when it can't read one. Links aren't followed.

## Opening a guide

Open the in-game menu and pick More → Guide. The row is only an outline if the game has no guide.

To read it without starting the game, pick Guide in Settings → System on the shelf: it opens the guide of the game in front. For PSP games and ports, that is the way in. The row only shows when the game has a guide, and Kid Mode hides the one on the shelf.

You can also set a Guide shortcut under Controls. This is unbound by default.

## Reading

| Button                          | Does         |
|---------------------------------|--------------|
| Up and Down                     | Scroll       |
| Left and Right                  | Pan          |
| <kbd>L1</kbd> and <kbd>R1</kbd> | Page         |
| <kbd>A</kbd> and <kbd>B</kbd>   | Zoom in, out |
| <kbd>X</kbd>                    | Wrap         |
| <kbd>L2</kbd> and <kbd>R2</kbd> | Previous and next chapter |
| <kbd>SELECT</kbd>               | Mark this page, or take the mark away |
| <kbd>START</kbd>                | Go back to the marked page |
| <kbd>MENU</kbd>                 | Help         |
| <kbd>Y</kbd>                    | Close        |

A guide opens at the largest size that shows 80 columns, and wraps by itself if a line is longer than the screen. Each guide remembers your place, size, wrap setting and marked page.

A chapter is a title with a line of `=` or `-` under it, or a line of its own such as `Chapter 3: The Bridge`. A guide without any has nothing to jump to.

## On the second screen

On a console with two screens, Guide and Booklet open on the bottom screen and the game goes on above. This works for every game that doesn't use the bottom screen itself: Nintendo DS games keep the guide over the game.

It is read with the finger, so the game keeps all its buttons. The keys are named on the screen: page, chapter, size, Mark Page and Marked Page, and Pictures or Guide to go from one to the other. Drag an enlarged picture to move it. Maps of the game go in the same folder as a [booklet](#booklets).

Close puts the bottom screen out. Picking the row again in the menu, or the Guide shortcut, does the same. Each guide and each booklet opens again where you left it.

## Booklets

A booklet is the pages of a manual as pictures. Put them in a folder named the same as the game, in the `Guides/` folder for the system:

| Game                    | Booklet                    |
|-------------------------|----------------------------|
| `Games/GBA/Pokemon Emerald.gba` | `Guides/GBA/Pokemon Emerald/1.jpg`, `2.jpg`, `3.jpg`… |

- Pages are `.jpg`, `.png` or `.webp`, in the order of their names: `2` comes before `10`.
- A page can weigh up to 32 MB and measure up to 8192 pixels a side, 16 megapixels in all. One that is too big or damaged says so, and the others still open.
- slot reads up to 500 pages. PDF files aren't read.

Open the in-game menu and pick More → Booklet. To read it without starting the game, pick Booklet in Settings → System on the shelf: it opens the booklet of the game in front. For PSP games and ports, that is the way in. The row only shows when the game has a booklet, and Kid Mode hides the one on the shelf.

| Button                          | Does               |
|---------------------------------|--------------------|
| <kbd>L1</kbd> and <kbd>R1</kbd> | Page               |
| <kbd>A</kbd> and <kbd>B</kbd>   | Zoom in, out       |
| D-pad                           | Pan an enlarged page |
| <kbd>MENU</kbd>                 | Help               |
| <kbd>Y</kbd>                    | Close              |

Each booklet opens on the page you left.

## Boxes

slot can also show the box a game came in: its front, its back and its spine. Put the pictures in a `Boxes/` folder on the card, in a folder for the system, named the same as the game:

| Game                    | Box                        |
|-------------------------|----------------------------|
| `Games/GBA/Pokemon Emerald.gba` | `Boxes/GBA/Pokemon Emerald.front.jpg`, `Pokemon Emerald.back.jpg`, `Pokemon Emerald.spine.jpg` |

- Pictures are `.jpg`, `.png` or `.webp`, with the same limits as the pages of a booklet.
- One side is enough. The ones that are missing are left out.

On the shelf, pick Box in Settings → System: it opens on the front of the box of the game in front. The buttons are those of a booklet. Each side shows whole first, then you can zoom in to read it. The row only shows when the game has a picture, and Kid Mode hides it.

PlayStation and Dreamcast games are shown in their CD case, with the front of their box on it. Fetch Missing Art saves it as `<game>.front.png`, and never replaces one that is there: to choose your own, put it in `Boxes/PS1/` or `Boxes/DC/` under that name. The picture in `Labels/` is the one on the disc.

## Previews

See what a game looks like before you play it. Put its title screen and up to four pictures of the game in a `Previews/` folder on the card, in a folder for the system, named the same as the game:

| Game                    | Previews                   |
|-------------------------|----------------------------|
| `Games/GBA/Pokemon Emerald.gba` | `Previews/GBA/Pokemon Emerald.title.png`, `Pokemon Emerald.game.png`, then `.game2.png`, `.game3.png` and `.game4.png` |

- Pictures are `.jpg`, `.png` or `.webp`, with the same limits as the pages of a booklet.
- One is enough. The ones that are missing are left out.
- Your own [screenshots](screenshots.md) of the game follow, the latest first, 20 at most.

On the shelf, pick Preview in Settings → System. The buttons are those of a booklet. The row only shows when the game has a picture or a screenshot, and Kid Mode hides it. slot doesn't download these pictures, and shows no video.
