# Changelog

## Unreleased

- Copy to a WebDAV share: the saves and states of a game with a `~` in its name, such as "Bare Knuckle ~ Streets of Rage", are now copied too. They were left out and counted as such.
- Copy to a WebDAV share: the copy now leaves from the shelf. On the console it waited for a game's picture to be on screen, so it never started.
- PlayStation and Dreamcast cases: the console's name on the spine is now its own lettering, in white. It was written in the menus' font, dark on dark, and the PlayStation's could hardly be read.
- Box art of PlayStation and Dreamcast games: a front that is almost square, as with Crash Bandicoot 3 - Warped (Europe), now fills its case. A thin dark band was left on each side. At most 3% of the picture is cut, as before. Not tried on the console yet.
- Copy to a WebDAV share: when a copy fails, for example because the server was off, Floppy tries again the same day from the shelf, after 15 minutes, then later each time, up to 4 hours apart. The message now says when the NAS does not allow writing, or could not keep a file because it may be full, instead of asking you to check the login. Not tried on the console yet.
- Copy to a WebDAV share: on an Apache server, every copy after the first was refused. Later copies now go through. Tried from a computer against Apache, lighttpd and rclone; not tried on the console yet.
- Sharper cartridge labels on every console that has cartridges, Nintendo DS included: a label bigger than its place is now shrunk the way the PlayStation discs are. Small print and thin lines are clearer. Floppy makes your labels again once, at the first start, and your own pictures are not touched. Not tried on the console yet.
- Box art of PlayStation and Dreamcast games: on the Box Art row, a front that Floppy trims is no longer offered a second time untrimmed, as with Crash Bandicoot 3 - Warped (Europe). Not tried on the console yet.
- Neo Geo games on FinalBurn Neo: the cheats the core offers are on the Cheats page again when RetroAchievements follow the game. Not tried on the console yet.
- Box art of PlayStation and Dreamcast games: Floppy now takes the fronts that were looked at one by one. floppy-art keeps a card for each game, without the picture, and Floppy downloads that picture from libretro, checks that it is exactly the one on the card, trims and shrinks it if needed, and keeps it on your card. A front known to be bad, such as a flyer, is no longer fetched from libretro. A game without a card is looked for by its name as before. A front you already have is never replaced. Not tried on the console yet.
- Join a friend who is not at home, for a GBA game on gpSP that your friend hosts on RetroArch, over a private network such as Tailscale that your home network can reach. Write their IPv4 address in `Config/retroarch-guest.txt`, and Remote Friend appears on the link screen. slot only joins, each time you choose it. Public addresses are refused. The farther away your friend is, the slower the link. Not tried with a real game or on the console yet.
- Dreamcast games in `.chd`: much shorter gaps in the sound as a game loads. Starting Sonic Adventure on an RG34XX SP, 0.5 s of sound goes missing instead of 1.3 s. The game now goes on while its disc is read. A part of the disc that can't be read is reported to the game instead of closing Floppy.
- Neo Geo games in `.zip` now show their real title instead of the name of their file: BLAZSTAR is Blazing Star, kof98 is The King of Fighters '98. The title is the one you see on the shelf, in lists, in the search, in collections and on the web page, and the games are put in order by it. The search still finds them by the name of their file. Nothing moves on the card: saves, states, labels, favorites and settings stay with the file, which keeps its name. A game Floppy does not know, and a `.neo`, show the name of their file as before. The titles come from MAME's Neo Geo list, in the public domain. Not tried on the console yet.
- PSP games: in hardcore, the message that refuses a state now fits on the screen ("Not available in hardcore"). In French, the question Eject asks now says "depuis" before the time, not "pour". Tried on an RG34XX SP.
- Pocket Mortys on the PortMaster shelf, if you have its port: its `PocketMortysTE` folder goes in `Games/PORTS`, with `gptokeyb` in it, and beside it a `Pocket Mortys.port` file holding the line `PocketMortysTE`. None of its files come with Floppy. Wi-Fi is off as long as it runs, so it can neither update itself nor play online, and is back on the shelf. SELECT and START together quit. It keeps its saves in its own `data` folder, which Floppy's backups do not copy. Started and quit on an RG34XX SP; not tried from the shelf itself yet.
- Floppy no longer crashes as it closes after a TIC-80 game.
- Box art of PlayStation and Dreamcast games: SELECT on one of them now has two rows, Box Art and Disc. On Box Art the case is shown shut, and Left and Right try the fronts it can have: the one it wears, those it wore before, then, over Wi-Fi, Floppy's own and libretro's, other regions included. X goes back to the one it wears. The front that leaves is always kept in `Backups/labels`, and a game never has two. Without Wi-Fi only what is on the card is offered. Not tried on the console yet.
- Cartridge shape, game by game: SELECT on a NES, Super Nintendo, Mega Drive or Master System game now has a Shape row. Pick the cartridge of another region (NES or Famicom, American or Europe and Japan, Europe and America or Japanese), or leave it on Auto, which is what you have today, publishers' own cartridges included. The label is always whole on the shape you pick, and X goes back to Auto. The choices are in `Config/cart_form.txt`, and go with your bag. Not tried on the console yet.
- Play on a TV from an RG34XX SP or another H700 console with an HDMI port. Plug the cable in, on the shelf or during a game: the picture and the sound go to the TV, twice as large with a margin all around, and the words of the menus are larger. A Bluetooth headset or a USB sound card in use keeps the sound. The TV then asks to stay, for 20 seconds: A stays, B goes back. With no answer, as on a TV that shows nothing, the picture comes back to the console by itself, and that TV is left alone until you pull the cable. Pull it at any time and you are back on the console where you were, in the game: nothing is loaded again. On the TV a USB gamepad is player 1, goes through the shelf and the menus too, and its middle button is MENU; Player 1 in MENU → More still swaps the two. PSP games and ports stay on the console's own screen. Closing the lid still puts the console to sleep. The way to switch the picture comes from unslot and slotPlus. Not tried on the console yet.
- GBA games linked with RetroArch: stricter checks on the packets received. Games that link today are not meant to change. Not tried on the console yet.
- On a console with two screens, read the guide of a game, or its maps and booklet, on the bottom screen while the game goes on above: MENU → More → Guide or Booklet. It is read with the finger, with keys named on the screen for the page, the chapter, the size and the marked page, and the game keeps all its buttons. Nintendo DS games, which use that screen, keep the guide over the game. In every guide, on one screen too, L2 and R2 jump from chapter to chapter, SELECT marks a page and START goes back to it. Not tried on a console with two screens yet.
- Bluetooth headphones: Bluetooth Headset in Settings → System finds a headset, pairs it and sends it the sound of the games, the shelf and the music, at a volume of its own. Once paired it comes back when you turn Bluetooth on, open the lid or switch the headset on, and the sound returns to the speaker when it leaves. It is off until you turn it on, and uses what BaseOS ships, with nothing to add. PSP games in PPSSPP and PC games keep the speaker or the headphone jack. Not tried on a console yet.
- TIC-80 games: put your `.tic` files in `Games/TIC80` and they get a shelf of their own, in PC cases. They play with the usual in-game menu, and what a game keeps for you (its persistent memory) is saved in `Saves/TIC80`. A game that quits from its own menu takes you back to the shelf. TIC-80 cannot keep a game in progress, so there are no states, no resume and no rewind there: Save State is off in the menu. Games that need a mouse or a keyboard, and those written in Ruby, Janet or Forth, do not play. The engine is [TIC-80](https://github.com/nesbox/TIC-80) 1.4.1 by Vadim Grigoruk, under the MIT licence. Not tried yet on the console.
- The music of the shelf no longer goes quiet for a moment under the sound of a cartridge, as when you set the level of that sound.
- Test Versions, in Settings → System under Check for Updates, off by default. On, slot also offers the versions published to be tried, and says that is what they are. Turn it off on a test version, and Check for Updates offers the last stable version again, even with a smaller number. slot first says what that costs: game saves stay, settings added since are lost, and recent states may not load. It copies your settings, lists and collections to `Backups/return/` before, and your protected states too when the older version would not know them. Every offer now shows its size, and nothing is downloaded before you press A. Not tried on the console yet.
- RetroAchievements now follow PSP games, in `.iso`, `.cso`, `.chd` and `.pbp`, with the account already set in Floppy: nothing to type in PPSSPP. The shelf shows the cup, the gauge and the count, an unlock is said on Floppy's own plate during the game, and it is sent once you are back on the shelf with Wi-Fi. PPSSPP never gets your account nor goes online for them. Hardcore in Floppy now bars loading states, rewind, cheats and slow motion in PSP games too. Where Eject left a PSP game is not lost to it: it is not resumed in hardcore, stays as long as the game has not saved since, and then moves to `Backups/saves`, on the card. A game needs to have been prepared on the shelf once, over Wi-Fi. Not tried on the console yet.
- In Castlevania: Dawn of Sorrow (Europe), DSperate skips the signature and Magic Seal drawing by default. Practice shows the example. Turn off Skip Stylus Drawing in Game Controls to draw them yourself. Hardcore keeps it off.
- Game Language, in the game settings: the language Nintendo DS, PSP and Dreamcast games find their console set to. It follows Floppy's until you pick Français, English, Deutsch, Español or Italiano. Nintendo DS and Dreamcast games were always in English before. A Dreamcast disc of one country keeps its own language. Only a game that has several languages and follows its console changes, and one resumed where you left it keeps its language until it is started afresh, with A held on the shelf. A real DS firmware in BIOS/ keeps the language it was set to.
- Some Nintendo DS games that only move with the stylus can now be played with the left stick, on a console with two sticks: The Legend of Zelda: Phantom Hourglass walks with it. The right stick then moves the stylus, and R2 still touches. DSperate has codes for about 200 games and knows yours by itself. Move with Stick, in MENU → More → Game controls, is only there in those games and turns it off, for this game or for every DS game. It stays off in hardcore. The codes are the work of shocoman, converted by bmpriest.
- Tap MENU while recording a button to cancel and keep the previous binding. Hold MENU and press another button to bind the combination.
- Both screens of a Nintendo DS game now show on a console with one screen: the top one large and sharp, the bottom one small beside it, or under it on a square screen. L2 switches them. Layout in MENU → More → Game controls shows the top screen alone, the bottom screen alone, or both, for this game or for every DS game. With one screen alone, Scale just under it keeps the DS shape or fills the whole panel. On a console with a left stick, the stick moves an arrow over the bottom screen and holding R2 touches it, so you can drag too; the stick is the D-pad again in the menus. L2 and R2 can be changed on the same page. The RG DS+ is unchanged. Tried on an RG34XX SP with both DS cores.
- The game controls page names each button as the game's console does: Cross, Circle, Square and Triangle on PlayStation and PSP, A, B, C, X, Y, Z and Mode on Mega Drive, A to D on Neo Geo, X and Y on Super Nintendo, Dreamcast and Nintendo DS. Turbo A and Turbo B stay where X and Y are turbo buttons. A button that does nothing on that console has no row.
- The picture kept with a state of a Nintendo DS game is no longer slanted: it shows the middle of the top screen.
- Every shelf now has a small drawing before its name at the top of the screen: the console, its pad or its sign, a tape for Music, a crate for Collections, a clock for Recents, an anchor for PortMaster, the heart for Favorites. The name is in a colour of its own, edged in white so it reads on any wallpaper, without a plate. Your own collections have the same letters. The PlayStation Portable is said "PSP" there.
- The game's title is now over the games, under the shelf's name, with its achievements under it: the cup, a gauge that fills with gold, and the count. The gauge is full only once every achievement is unlocked. The top right corner is free.
- The message of an unlock is on a plate made like the slot bar, grey or black with it, with the letters standing out of it. On the shelf it is now said at the bottom, over the slot, so it hides neither the name nor the title.
- The music player is now a red boombox: the tape goes in when an album starts, its reels turn, the loudspeakers follow the lows, and there is no slot bar on that screen. The Music shelf shows one large cassette between its neighbours, and Left and Right change album as they do with the games. The tracks are on the green screen of the boombox, five at a time. The player says under it that L1 and R1 go back and on.
- Turn the music off: START on the boombox ejects the tape, and Turn Off Music in MENU does the same from any shelf while a track is in the player.
- On the shelf, no game is smaller than a PlayStation case nor larger than a Game Boy Advance cartridge any more: those of the NES, Game Boy, Game Boy Color and Game Gear are smaller, and so are the tall cartridges of the Mega Drive and the Japanese Master System. Each console's games are halfway between the title and the slot bar, on every screen; those of the Master System and the Game Gear stand a little lower, for their tallest cartridges.

- Every shelf now has its name at the top for good, in the same frame as Collections, and the game's title shows as soon as you arrive. How many games of a console you have finished still shows there first for a moment, on its own.

- The bar of the Music and Collections shelves has only the battery, the network and the time: no slot, since no game goes in from there. The time of the Music shelf is no longer at the top.

- A game no longer starts with a message about its achievements. The ones you unlock while you play are still announced, and the shelf keeps its trophy counter.

- The Collections shelf is now a room of wooden crates, one for each collection, with its first games standing in it and its name on a paper label. Favorites is the red one with the heart. A collection with a cover of its own shows it whole, as a poster in its crate. A opens a crate: its games come up, then you are on its shelf..

- When the lid opens, slot now checks that the screen, the sound and the Wi-Fi came back, and starts again the one that did not, a few times at most. Each sleep is noted step by step, with its times, in the diagnostic report. It names no game and no network, and the time before power off does not change. The sleep and card logs are dated in the time of the city picked in Settings.

- A GBA game on gpSP can host one RetroArch player on the same Wi-Fi. The link screen shows the address and port to enter on RetroArch.

- A phone as player 2's gamepad, with nothing to install: Phone as Gamepad in MENU → More, during a game a second gamepad can play, brings your Wi-Fi back and shows a QR code, an address and a 4-digit code. The phone, on the same Wi-Fi, gets the buttons of that console in its browser, and nothing else of the card. One phone at a time. A gamepad plugged into the console plays instead of it. Off until you turn it on, and off again when the game ends. Not tried yet with a real phone on the console.
- Two players on one console: plug a USB gamepad into it during a NES, Super Nintendo, Mega Drive, Master System, Neo Geo or PlayStation game and it is player 2. Player 1 in MENU → More swaps the two until you leave the game, and is only there while a gamepad is. The gamepad only plays: menus and shortcuts stay on the console's own buttons. Its left stick works as the D-pad. Unplug it and plug it back at any time. It takes no part in a link between two consoles. Not tried yet with a real gamepad on the console.

- Copy changed saves and states to a WebDAV share from Gamebit. Copies go one way and run on the shelf when Wi-Fi is already connected. A copy that a game, the lid or the Wi-Fi stops goes on when you are back on the shelf. A file that cannot go is left out and counted, and the others are still copied.
- A GBA game on gpSP can link with RetroArch on a computer of the same home network: pick RetroArch on the link screen. slot finds the computer, or asks for its address and remembers it. The computer needs an up-to-date RetroArch, its gpSP core, the same game file and no netplay password. Your save follows the same rules as in the other links. Never tried with a real RetroArch yet, only with a stand-in.
- See what a game looks like before you play it: Preview in Settings → System shows its title screen, up to four pictures of it, then your latest screenshots. Put the pictures in `Previews/<system>/`, named `<game>.title.png`, `<game>.game.png`, `<game>.game2.png` and so on. The row is only there when the game has one, and not in Kid Mode. Pictures only, no video.
- RetroAchievements now recognizes Nintendo DS cartridges and Dreamcast discs on the shelf and follows them in the Floppy emulator. Dreamcast supports GDI and CHD, single-data-track CUE, and the first disc of an M3U in one of these formats. Saved games and the existing RetroAchievements settings work as before. Real games, account sign-in and unlocks on the console are unverified. On the H700 consoles, Nintendo DS games on DSperate are followed too: seen on the console with New Super Mario Bros. and its 112 achievements, without an unlock yet.

- Two players on the same NES, Super Nintendo or Neo Geo game, one on each console, over the link that Game Boy and Game Boy Advance games already use: the one who hosts is player 1, the one who joins is player 2. Both need the same game and the same version of the emulator, and are told when they differ. The joiner's own save is left alone. Tested on a computer with a stand-in emulator only: not yet with a real game, nor on two consoles.
- Shelf Music in Settings → Shelf → Ambience plays the tracks of your `Music/` folder in a random order while you are on the shelf and in its menus, at its own volume. It is off until you turn it up. It fades out when a game starts and picks the track up where it was when you come back. The music player always goes first. With nothing to play on the card, the row says No Music.
- Favorites and your collections are now in one place: the Collections shelf, after Recents. Favorites comes first, then your collections, three to a row, with their cover or their first games. A opens one, B comes back, START renames it, deletes it or changes its cover, and the last place makes a new one. An empty collection stays in sight: A ticks its games. Shelf Mode set to Collections still hides the systems, but no longer gives each collection its own place in the row. Nothing changes on the card or in Kid Mode, where this shelf never opens.
- The Favorites shelf now has its red heart before its name, at the top.
- PlayStation and Dreamcast games now come in their CD case, as PC games do: a black spine for the PlayStation, a blue one for the Dreamcast, and the front of the box shown whole. When you start one, the case opens, its disc goes into the slot and the case shuts; it comes back the same way. Fetch Missing Art looks for the front, in another region when yours has none, and saves it in `Boxes/`, away from the disc's own picture. A front you put there yourself is never replaced. Without one, slot prints the title on the case. slot no longer prints a box on a disc by itself: a disc with no picture of its own keeps its title.
- PSP games eject like the others: Eject, or MENU held for a second, leaves at once when your place is saved for next time, and the UMD comes out of the slot when you are back on the shelf. With resume off, or when the card refused the state, the question about unsaved progress is still asked. The menu's slot is now the PSP's own.
- PSP games now have slot's own in-game menu: Resume, Save, Load, More and Eject, in the same letters, with the same bar and the UMD seated in the slot. Each save slot shows its date and its picture, and saving over a state from this menu always asks first. More opens PPSSPP's own menu, whose settings, cheats and messages now wear slot's colors and letters. `Config/psp-pause-menu` is no longer used.
- PSP games in PPSSPP now save a state, load one and fast-forward on the shortcuts picked in Settings, on a card already in use too. They stayed on SELECT+R1, SELECT+L1 and R2 whatever you had picked. A key you changed in PPSSPP itself stays as it is.
- PSP games in PPSSPP now run on the time of the city picked in Settings, like the games slot plays itself.
- Kid Mode on one shelf can show only the games you pick one by one: set Kid Shelf to Kid Games, then tick them in Choose Games. With no game picked, nothing opens. A card already in Kid Mode changes nothing.
- In Kid Mode on one shelf, a console or a collection, an invite to link shows only for a game on that shelf. It could start a game from another one.
- A collection renamed in Gamebit stays the child's one shelf, stays hidden and keeps its view, as when it is renamed on the console. A name that only changes its capitals is now changed on the card too.
- Kid Mode on one shelf no longer opens All Games when that shelf is emptied or deleted: it stays locked, with nothing on it, until a parent picks another. A game that isn't on the child's shelf no longer resumes when the console starts.
- A cover replaced in Gamebit is taken off the card once no collection uses it. The cover of a deleted collection stays, with its copy in `Backups/collections`.
- Covers to choose from are in one alphabetical order, accents included. A collection file saved in UTF-16 is left as it is instead of being spoiled.
- The console now has the RomM row in Settings → Tools, to pair it with your RomM server. Games you send from RomM arrive on the shelf, for every console slot plays, one file per game for now.
- The save of a game from RomM goes to your server after you play, and comes back on your other consoles. When it was played on two of them, the later one is kept and the other stays on the card, in the copies of the game. A console paired before this must disconnect and pair again.
- A game you copied to the card yourself can share its save through RomM too: send it from RomM once. If its file has the same name and size there, nothing is downloaded and its save goes to the server from then on. A game that is zipped on the server is not recognized.
- The save of a Famicom Disk System game, and of a Neo Geo game, now goes through RomM too.
- The saves of a PSP game go through RomM together, all its folders at once: when two consoles played it, the later one is kept and the other stays on the card, whole, in the copies of the game. A `.chd` doesn't say which game it is, so its saves stay on the console, and so do those of two games with the same disc number.
- Where you left a game travels through RomM with its save: your other consoles add it to the states of the game, to load when you like. It comes only with the same save and the same version of slot's core, and never takes the place of a state you have. PSP games keep theirs to themselves.
- Play a translation or a hack without touching the ROM: put a `.bps`, `.ups` or `.ips` patch in `Patches/<system>/<ROM name>/` and a second cart appears next to the original, with its own saves, states and settings. For every cartridge system, Neo Geo in `.neo` and DS included: for those two the game is made on the card at its first start, which takes longer and needs room for the whole game, and only the last one played is kept. A patch that is damaged, or made for another version of the game, starts nothing and says so. An `.ips` patch doesn't say which version it was made for: slot only refuses one it can tell is wrong. A game that has patches can't be renamed from the web page.
- When you rename a game that has patches, the web page now says why it can't be done.
- A patched game now has its own RetroAchievements, when RetroAchievements knows that version. slot identifies it when you first play it, so the first game earns nothing: its achievements arrive back on the shelf, over Wi-Fi, and count from the next one.
- RetroAchievements counts are right again: a warning from the server was counted as an achievement, one too many in every game, and a version RetroAchievements doesn't know showed 2 out of 2. Such a version now shows none.
- RetroAchievements now work for PlayStation games, in `.chd`, `.cue` and `.m3u`. slot prepares your discs one by one on the shelf, over Wi-Fi, and picks up where it stopped. A game on several discs keeps its achievements when you change disc. A `.pbp` has none: RetroAchievements can't identify it.
- The in-game menu now opens on the same five rows in every game slot plays itself: Resume, Save, Load, More and Eject. The other rows moved to More, where an undo comes first while there is one. A row you can't use right now stays in its place, with only the outline of its letters.
- Sort By in Settings → Shelf puts the games you played last, played the longest or added last at the front of each shelf. Play time is counted from this version on, with the menu and sleep left out. PSP games and ports count from start to exit. A small line above the slot says why a game is there: "Played yesterday", "12 h 40 played", "Added today". The games already on the card when you install this version count as old.
- The moving bag now brings play time and last played too. A game played on both cards keeps the longer time and the later date; the two times are never added up, so unpacking the same bag twice changes nothing. Before you unpack, the web page tells you when play time or a last date will change.
- Check Games in Settings → System reads the card and lists the files that are missing, empty or damaged, before a game refuses to start. Press A on one to see where to put it back. Nothing on the card is changed by the check.
- Check Games can now repair a `.cue` or `.m3u` that writes the name of a file with other capitals, or with its accents encoded another way, when that file is right beside it. It shows each line before and after, and changes nothing unless you choose Repair. The original goes to `Backups/repair` first, and no game file is renamed or deleted.
- Write notes on the game you're playing: MENU → More → Notes, on every system slot plays itself. The game stays paused while you type. They are plain text in `Notes/<system>/<game>.txt`, one note per line, so you can also write them on a computer.
- Notes in Settings → System opens the notes of the game in front, without starting it. It works for every game, PSP and ports included.
- Read a game's text guide from the shelf too: Guide in Settings → System opens `Guides/<system>/<game>.txt` where you left it, for every game, PSP and ports included. Lines too long for the screen now wrap by themselves, guides written on Windows keep their quotes and dashes, and slot says so when a guide can't be read.
- Read a game's booklet: put its pages as pictures in a folder named after the game, `Guides/<system>/<game>/`, then MENU → More → Booklet. Pages turn, zoom and pan, and each booklet reopens where you left it. Booklet in Settings → System opens it from the shelf, for every game, PSP and ports included.
- Kept Copies in Settings → System lists the older saves of the game in front that slot kept in `Backups/`, with what each was kept before and its date. Press A on one to put it back: the save it replaces is kept first, so you can go back. For PSP, ports and Neo Geo, all the files of a save are kept and put back together. Not for PSP games in `.chd`.
- Give a game a status: hold X on the shelf and pick To Try, Playing, On Hold or Finished. It works for every game, PSP and ports included. In a game, it's Game Status in MENU → More. Finished is still the only one with a check on the cart. The others are kept in `Config/status.txt`.
- Notes and statuses now go to your linked consoles, like Favorites and Finished. Notes written on two consoles are all kept, on both; a note you changed or deleted follows. A game has one status: when two consoles gave it one, the one from the file changed last stays. What a sync takes away is copied to `Backups/sync` first. A console on an older version keeps syncing the rest.
- Hidden games and shelves, play time and last played now go to your linked consoles too. The first sync hides on both what either one hid; after that, what you hide or show follows. A console in Kid Mode keeps its own hidden games. A game played on two consoles keeps the longer time and the later date: the two times are never added up. A console on an older version keeps syncing the rest.
- The automatic collections are gone: the shelves slot made by itself for series and for statuses, and Auto Collections in Settings → Shelf. Hold X still gives a game its status, and your own collections stay as they are. Nothing on the card is erased: `Config/series.txt` and the old `Finished Games.txt` are left alone, only no longer shown. If one of these shelves was the child's one shelf in Kid Mode, it is now empty and stays locked until a parent unlocks it and picks another.
- The moving bag brings the statuses too. A game that already has one on the card keeps it, even when it is finished in the bag, and the web page says how many will be added. An older slot leaves the statuses out and unpacks the rest.
- Go back to where a session began: States now shows Session Start, the moment you last resumed the game, however long you have played since. It stays beside your 10 states without counting among them, and starting a game fresh leaves it alone. Session Start and Before Load have their date under their name. On every system slot plays itself; PSP games in PPSSPP and ports keep their own states.
- Protect a save state: press START on it in States and a gold padlock says it's protected. An 11th save no longer pushes it out, Y won't delete it, and it doesn't count among your 10. Press START again to give it back. Each game can have 10 protected states. The web page shows the padlock as well, and won't delete a protected state.
- PSP games and ports write their saves themselves, and a full card lost them without a word. slot now says so before the game when the card has less than 1 MB left or is read only: press A again to play anyway. Back on the shelf, it says when the card refused a save. The settings a port couldn't save are put back at its next start, as long as the console stays on.
- Famicom disks and DS games on melonDS get the same warnings: their emulators write the saves themselves. Back on the shelf, slot also says when one of these saves was left empty or cut short.
- The save of a Neo Geo game, in `.zip` or in `.neo`, is no longer lost when the card is full, or was swapped during the game. slot now keeps it and writes it once the card takes it, as it does for its other systems. The saves already on the card are used as they are.
- The first time you play a game each day, slot keeps its save as it was before. Kept Copies lists it as "Before playing". Nothing is written when the save hasn't changed since its last copy. It works for every system, PSP and ports included, except PSP games in `.chd`.
- When the card refuses the saves of more than one game, the red alarm now names each of them in turn. It also says when the card has been taken out, even on the shelf, and Sync Now says that it is waiting for the card instead of that the sync failed.
- slot no longer stops when a save exists only in its memory. Turning the console off, restarting it, repairing the card, installing an update or starting a PSP or PC game first says "A game is not saved"; do it again within 10 seconds to go on anyway. Asleep, the console stays asleep until the card takes the save, unless the battery runs out.
- A save state the card refuses is no longer lost: slot keeps up to three in memory, tries again every 10 seconds and says when it's saved. You can already load it, undo it or see it in the album, and the red alarm names it until then. Small settings the card refused are written again too, and a load says so when the moment before it couldn't be kept.
- Play your music from the shelf: put your albums in `Music/<album>/` or `Music/<artist>/<album>/` and a Music shelf appears after the consoles, one cassette per album. A opens an album and plays a track, L1 and R1 change track in the list, and the next one follows by itself. The player shows the cassette turning and bars that follow the sound, goes back and forward 10 seconds with Left and Right, and has Shuffle and Repeat; START opens it again. The music goes on in Settings and with the lid closed, and stops when you start a game. For the lid, turn the console off once after this update. It plays `.mp3`, `.flac`, `.ogg` (Vorbis), `.m4a` (AAC-LC) and `.wav` files, under the title written in the file when there is one. A file that can't be read says so and is passed over.
- A save state that exists only in memory now holds slot back like a save does: turning the console off, or anything else that stops slot, first says "A game is not saved".
- Groundwork for bringing over a library from another frontend: the console can keep a short description of a game, in `Descriptions/<system>/<game>.txt`, and take a picture only for a game that has none. The web page does not use it yet.
- The same groundwork now covers the games of every system slot plays, not only Game Boy, Color and Advance: their list, a first picture and a description. The web page still shows the same systems as before.
- For the same groundwork, a picture of any shape can be laid whole on a cart's label, on a plain ground of its own colour, and never cut. The list of games also says which ones have a description.
- Import a library, on the Tools page of Gamebit: choose the folder made for another frontend on your computer, see what each game would get, and the games that have no picture or no description receive theirs. Nothing already on the console changes. A game's page shows its description, and can delete it.
- When slot refuses a file sent from the web page, it reads at most 64 MB of what is left, for a minute at most, then closes the connection. One endless upload could keep it busy without end.
- On a console with two screens, a game that isn't a DS game now shows its messages over the picture, as on one screen: a state saved, an achievement, an invitation to link and the red alarm of the card. Its screenshots are taken too: slot never took them there.
- Make your own collections: hold Y on a game and tick the ones it goes in, or name a new one. Each has its shelf after Favorites, with games of any system, PSP and ports included, in the order you added them. A quick Y is still the favorite. They are plain text in `Collections/`, one per file; those left on your card by an older version come back by themselves. When you rename or delete a game on the web page, its collections follow. Kid Mode set to Shelves doesn't show them, but one can be the child's one shelf.
- See which buttons work in the game you're playing: MENU, then START. The sheet shows the buttons as you've set them, and leaves out what this game can't do. PSP and PC games don't have it.
- The same sheet for the shelf: MENU, then START. It shows what the buttons do on the shelf you're on, and how to leave a PSP or PC game, which runs without slot.
- Nickname in Settings → System is now on the consoles with two screens too: it is the name your other consoles see when they sync.
- Bring over an old card: put the card of another Floppy or another console in your computer, then choose it in Gamebit → Tools. Its saves, favorites, finished games and history come over, with the game statuses and play time of another Floppy, and you see what will change first. When a game has another save on the console, that one stays unless you say otherwise. The old card is only read.
- In the normal style, a name too long for its row in a list now ends after a whole letter with three dots, as it does in the pixel style. It was cut through a letter, or lost its last words without a sign.
- Put a collection in your own order: on its shelf, hold SELECT to take the game in front, move it with left and right, then A puts it down and B puts it back. In the list of collections (hold Y), START on one lets you rename or delete it. Deleting asks first, leaves the games on the card and keeps the file in `Backups/collections/`.
- Pick a Collection Cover in a collection's START options. The cover fits whole on the shelf, over a soft version of the same image. Automatic uses the collection's matching wallpaper or the usual backdrop.
- The moving bag carries your collections. When a collection already exists, it keeps its cover and order and adds only games it does not have. Copy the cover images separately.
- In Gamebit, open Games then Collections to see a list in order, rename or delete it, and upload a PNG cover. Deleting the collection keeps its games and a copy of the list in `Backups/collections/`.
- See the box of a game: put pictures of its front, back and spine in `Boxes/<system>/`, named `<game>.front.jpg`, `<game>.back.jpg` and `<game>.spine.jpg`, then pick Box in Settings → System. Each side shows whole, and you can zoom in to read it. It works for every game, PSP and ports included, and the row is only there when the game has a picture. Rename a game from the web page and its box follows; delete it with its saves and its box goes too.
- Show a shelf as a list: Settings → Shelf → Shelf View, on the shelf you are on. Each shelf keeps its own view. In the list, Up and Down change game, Left and Right jump to the next letter, and every game shows its name. The Music shelf stays as it is.

- Shelf View can also show a grid. Left and Right move one game and Up and Down move one row.
- Settings → Shelf → Accessibility offers Larger Text for the settings menu. Rows stay readable when the available width limits the enlargement.
- Read a game's imported description from the console menu, on the shelf or in game. It uses the guide reader and starts with wrapped lines.

- Accessibility offers High Contrast for the settings menu. It puts a solid black background behind the words, including when settings are open over a game.
- Accessibility offers Reduced Motion. Cartridges move directly to the chosen game, shelf titles change without fading, and the in-game menu footer appears without sliding.
- With Reduced Motion on, long titles in the shelf list stay still and end in an ellipsis when space runs out.
- With Reduced Motion on, messages stay visible until their usual deadline, and the card alarm stays red without pulsing.
- Mystery Box in Settings → Shelf starts a game you never played, drawn from the shelves you can reach. After five minutes of play, slot asks: keep it, or go on to the next one. The game waits behind the question and is saved as usual either way. When no new game is left, it says so. PSP games and ports are left out, because slot is off while they run.
- A new card is guided a little further: after the language and the clock, slot offers to connect to Wi-Fi, then to show the code that opens Gamebit on your phone, to add your games. B passes each question, and they never come back. Without a router, your phone's hotspot will do. A card already in use sees nothing new.
- Ambience in Settings → Shelf: four colors for the menus besides the original ones, a volume for the cartridge and printer sounds, a volume for button clicks on the shelf and in the menus (off until you turn it up), and Silent Start, which keeps the console silent when it is turned on until you press a volume key or unmute. PSP games played in PPSSPP keep their own sound. slot starts again once you leave Menu Colors. High Contrast keeps its black background. Nothing changes until you set it.
- The sun of the Boktai games is gone, with its Sunlight Up and Sunlight Down shortcuts: a cheat does it. Your other shortcuts stay as they are.
- The paper behind the labels, the Retro Game Corps boot screen, the circuit boards and Gamebit's Boot Logo page now show the FLOPPY mark instead of the old name.
- When a game can't keep up with Preemptive Frames on, slot lowers it by itself, one frame at a time, and says so once. If recording for Rewind is what slows the game, slot stops it and says so too. Both last until you eject the game, and your settings stay as you chose them.
- Rewind records with one copy less, and no longer makes the game wait when it falls behind.

## [1.16.0](https://github.com/slot-cfw/slot/releases/tag/v1.16.0)

- Carts with no label art now get their title handwritten on the plastic in black or white marker.
- Link play works with Kid Mode. When you host a game that's on a kid's card, an invite pops up on their screen with your nickname and the game.
- Nickname is a new setting, the name other players see when you host a link.
- Link messages are clearer, and say what to do next.
- Frame Blending runs on the GPU under every core, so Ghosting now works on gpSP and Gambatte too, not just mGBA. (@pvaibhav)
- Overlays: drop a `.png` into `Overlays/GBA`, `Overlays/GBC` or `Overlays/GB` and pick it in the Overlay row of that system's Screen page. A `_tile.png` repeats across the game, any other overlay covers the whole screen. No overlays are included with slot.
- Sound plays through a USB-C audio adapter when one is plugged in. (@machomano11)
- The Turbo Buttons setting is gone. To turn turbo off, clear Turbo A and Turbo B in Settings → Controls.
- A screenshot thumbnail that was still loading when you left the gallery now shows when you come back. (@ErioGH)

## [1.15.3](https://github.com/slot-cfw/slot/releases/tag/v1.15.3)

- Auto Load State was split into two rows: Resume on Insert and Resume on Power On. Having these two behaviors split allows for all the combinations that y'all have requested.
- The Shelf wallpaper option is now called Per Shelf. A shelf or collection without its own file shows `Default.png` from `Wallpapers/`, or a black background if there isn't one.
- With Wallpaper set to Per Shelf, a collection without its own wallpaper no longer shows `Favorites.png`.
- slot's bundled wallpapers are now seeded as `Slot.png` and `Slot Blur.png` in `Wallpapers/`, so you can delete them like any other wallpaper. Random and Per Shelf no longer fall back to slot's bundled wallpaper.
- Battery Display in Settings → System shows the battery as an icon, a percentage or both. The settings menu is regrouped.
- Changing Wallpaper Tint now shows the shelf for a moment with the new tint.
- The settings menu on the shelf now shows the battery and clock in the top corners, like the in-game menu.

## [1.15.2](https://github.com/slot-cfw/slot/releases/tag/v1.15.2)

- Load State on Insert is now Auto Load State, with a new Power On option. Carts you insert start fresh, but powering on still picks up the game you were playing. On and Off are now Always and Never. Save State on Eject is now Eject Save State.
- With Wallpaper set to None, Cart Studio's cutting mat now slides in once instead of appearing twice.

## [1.15.1](https://github.com/slot-cfw/slot/releases/tag/v1.15.1)

- With Game Titles on, the game's title now fades out instead of staying on top when editing a collection.

## [1.15.0](https://github.com/slot-cfw/slot/releases/tag/v1.15.0)

- Collections let you group games across systems. Hold Y on a game to add it to one, or hold SELECT to pick several and press START. Collections stack behind Favorites on L2 / R2, or set Settings → Shelf Mode to Collections to give each its own spot in the row. On a collection, hold Y to take a game out, press X to move a game, and hold X to move the whole collection.
- Game Boy Advance Video now sits behind Game Boy Advance. Press L2 / R2 on the GBA shelf to switch between them, and slot comes back to the one you used last.
- Kid Mode is a new setting in Settings → General. It locks down slot so a kid can only pick a game and play it.
- GBA games with a clock on the cart, like Boktai and Pokémon Ruby, Sapphire and Emerald, now read the time in your city instead of UTC.
- Rumble works in Gambatte, for Game Boy carts with a motor like Pokémon Pinball.
- ROMs with a space or a dot at the end of the name, like `Super Mario Land .gb`, are renamed at boot. Their saves, labels, favorites and collections are also renamed. These filenames were causing issues with save state folder creation and fired off the scary red banner.
- slot.local now answers alongside the BaseOS hostname, and slot uses BaseOS's network time instead of its own. The Gamebit receipt prints the name the device answers to, and A skips the print.
- The LCD3x shader is now called LCD. On 4:3 devices it draws its stripes to fit the screen, so they no longer band and shimmer at GBA's 2.67x. 3:2 devices keep LCD3x as it was.
- A GBA game and a Game Boy game with the same name now each keep their own core, and START opens the right board for each.
- Pikachu talks again in Pokémon Yellow, on both Gambatte and mGBA. The Game Boy pop fix in 1.14.0 had silenced his voice.
- The no-network notice fits on screen.

## [1.14.0](https://github.com/slot-cfw/slot/releases/tag/v1.14.0)

- Gambatte is a new core for Game Boy and Game Boy Color, and the default on new cards. Existing cards stay on mGBA. Press START on a Game Boy cart to switch cores. Saves and the clock carry over between them.
- Game Boy and Game Boy Color audio no longer pops going into and out of silence, on both Gambatte and mGBA.
- Brightness has six new software steps below the lowest backlight level.
- Press X on the shelf to take a game off Recents. It can be rebound under Settings → Controls → Shelf as Remove Recent.
- Large shelves scroll more smoothly. slot keeps an index of ROM headers and a faster label cache, so moving along the shelf no longer reads ROMs or source labels. Existing label caches are converted, not redrawn.
- slot keeps a log of the last five link attempts in `Logs/slotlink.log`.

## [1.13.0](https://github.com/slot-cfw/slot/releases/tag/v1.13.0)

- OTA Updater: Open the menu on the shelf and pick Network → Check for Updates. It checks if there is a new release of slot or BaseOS.
- Network is a new menu for Wi-Fi. It lists your saved networks, with Scan for Networks at the bottom to join a new one. A network that rejects your password offers to try another, and isn't saved.
- Gamebit is a web UI for managing the card over Wi-Fi. Start it from Network, then go to `slot.local` and enter the pin or scan the QR code. You can add and remove games, saves, labels, guides, BIOS files and the boot logo, and browse the card's files.
- On device Cart Studio where art can be fetched over Wi-Fi. Fetch Missing Art on the Network page gets labels for every game without one.
- Set Automatically is a new row in Date & Time when Wi-Fi is set up. It keeps the clock right from network time.
- `Shelf` is a new Wallpaper option that follows the shelf you're on.
- slot now loads RetroArch's compressed saves.
- Guides can wrap to the screen. Press X to turn it on, and each guide remembers its place, size and wrap setting.
- Shimmerless shader is hidden for GBA on 3:2 screens as it has no effect.

## [1.12.0](https://github.com/slot-cfw/slot/releases/tag/v1.12.0)

- Boktai's solar sensor works on mGBA. The sun follows the clock: none at night, brightest at noon. Sunlight Up and Sunlight Down are new shortcuts to set it by hand for the current session.
- Shimmerless is a new shader on every system. It keeps pixels sharp and gives each one the same width, so the picture doesn't shimmer as it scrolls when the screen isn't a whole multiple of the game.
- Saturation and Contrast are new rows in Settings → Screen → General and on the in-game Screen page. Both go from Off to 9 and apply to the whole screen.
- A bezel can be made for one Scale by ending its name with `_spscreen`, `_integer` or `_fit`. It only shows under Bezel while that Scale is picked, and changing Scale switches to the version with the same name.
- A bezel that's solid from just under the game to the bottom edge, like AGS-102, now puts the game at the top of the screen on 640×480 devices, for GBA, Game Boy and Game Boy Color.
- The Default Game Boy Color bezel in Fit on 640×480 devices shows just the power light, without the cut-off POWER label beside it.
- Reset Game is a new shortcut that starts the game over from power on.
- Game guides: put a `.txt` with the game's name in `Guides/GBA`, `Guides/GB` or `Guides/GBC`, and Guide shows up in the in-game menu.
- Game Boy and Game Boy Color games on mGBA no longer flash a frame of stray tiles and sprites when the screen comes back on, as in Pokémon Pinball when the ball moves between the top and bottom of the table.
- Frame Blending's LCD Ghosting is now called Ghosting, and the Fast Forward Toggle shortcut is now FF Toggle, so both fit on 640×480 screens. A long button combo is drawn smaller instead of running into its row's name.

## [1.11.0](https://github.com/slot-cfw/slot/releases/tag/v1.11.0)

- Headphones no longer buzz a few seconds after the sound stops. slot keeps the audio device open while headphones are in.
- slot leaves the CPU at its full fixed speed again, as it did in 1.9.0. `schedutil` will have to be revisited.
- Fast Forward Toggle is a new shortcut. One press turns fast-forward on and the next turns it off. It's unbound by default.
- Fast Forward has a 1.5x speed, for games where 2x is too fast.

## [1.10.0](https://github.com/slot-cfw/slot/releases/tag/v1.10.0)

- Screenshots: Press SELECT + X while you play. Once you take one, you can pick Screenshots in the in-game menu to view them. They're saved as `.png` in `Screenshots/`.
- Scale, a new row on each system's Screen page, sets how big the picture is.
- Stretch, on the Game Boy and Game Boy Color Screen pages, sets how far L1 stretches: Classic, matching GBA SP behavior of only widening, or Full Screen.
- The Default Game Boy and Game Boy Color bezels have additional versions that fit the Integer and Fit modes.
- Frame Blending can be toggled on each system's Screen page. This smooths games that flicker sprites every other frame. Mix blends each frame with the last; LCD Ghosting, on mGBA only, leaves a fading trail like the original screens.
- Date & Time takes a city instead of an offset from UTC, and moves the clock for daylight saving on its own. A new Clock row allows you to pick 24-hour or 12-hour time.
- Game Boy Advance Video carts get their own shelf when placed in `Games/GBAV`. Game Boy Player support is disabled for this shelf.
- Removed the last brightness step that turned the backlight completely off.
- Powering off or restarting closes the audio device first.
- The jumped-to letter on the shelf is drawn at the title size.

## [1.9.0](https://github.com/slot-cfw/slot/releases/tag/v1.9.0)

- mGBA no longer crashes on an empty resume state, which a card repair can leave behind. Booting with that cart in the slot crashed slot every time.
- Saves, states, settings and slot's log reach the card as soon as they are written, not up to 30 seconds later. That shrinks the window in which pressing reset or the battery dying can leave the card read-only.
- A game's own save is written to the card every minute while it plays. The resume state is written every 5 minutes instead of every minute.
- If a game takes slot down while it loads, slot starts on the shelf next time instead of loading it again.
- A core that stops answering no longer freezes slot. Saving waits at most 2 seconds for it, and ejecting at most 10 before slot restarts.
- Caching New Labels no longer stays up forever on a label it cannot read. After 20 seconds without progress the shelf comes up, and a label that crashes its decoder is skipped.
- GBA can use your own bezels on 640x480 devices. Add .png files to `Bezels/GBA` and pick one in Settings > Screen > Game Boy Advance > Bezel. On 720x480 devices a GBA game fills the screen, so there is no bezel.
- A card repair no longer hangs on a card too damaged to check. Each step is given up on after a time limit, the repair reports that it failed, and the device restarts.
- For 30 seconds after a save or a load, the in-game menu now offers Undo Save or Undo Load under Resume. This option is also accessible with X on the state switcher screen.

## [1.8.1](https://github.com/slot-cfw/slot/releases/tag/v1.8.1)

- Game Boy games on an MBC2 cartridge, such as Kirby's Pinball Land, no longer freeze after the boot screen. mGBA crashed on the first read of their save RAM; slot now builds it with upstream's fix.
- Load State on Insert, a new row on the Gameplay page, decides whether putting a cart in, or booting with one in the slot, loads its state. Auto Save on Eject is renamed Save State on Eject and only decides whether ejecting saves one.
- Holding Up or Down to jump through the shelf a letter at a time no longer empties the shelf.
- The BaseOS startup sound plays again. slot no longer takes the speaker while it boots, only once it has something to play.
- Save states and rewind are smaller: slot no longer keeps the extra space mGBA sets aside before a game finds its save chip. Metroid Fusion's states drop from 528 KB to 430 KB.
- Fast Forward can be set to Off, so holding it does nothing.

## [1.8.0](https://github.com/slot-cfw/slot/releases/tag/v1.8.0)

- Controls are remappable. Split between three categories: In-Game buttons, Shortcuts, Shelf keys. All three are global.
- The in-game menu and the shelf menu share the carousel footer, with button art legends that follow the light and dark themes. (@MarkusMaribu)
- Game audio plays at 48 kHz through a filtered resampler, so high frequencies no longer fold back as grit. mGBA benefits most.
- When the SD card turns read-only, SELECT + START repairs it: slot steps aside, checks FAT32 or exFAT, and restarts.
- Power off, including the shutdown after the lid has been closed for 3 minutes, no longer hangs on a black screen: the Wi-Fi driver is unloaded first, as Restart already does.
- If slot stops responding with the lid closed, a separate watcher powers off a minute after the Lid Off time.
- Run-Ahead is removed. It scrambled saves in games with a 128 KB flash chip, such as Super Mario Advance 4. May revisit in the future.
- Turbo A and Turbo B have their own rows on the In-Game controls page and can be moved off X and Y.
- Shortcuts and shelf keys take any two buttons held together, such as L1+R1. In a game the first button still reaches the game at once; the second fires the shortcut. SELECT, START and MENU only work as the first button.
- Setting a control that something else already uses shows a warning naming it, such as "Same as Fast Forward", and marks both rows with a warning triangle.
- Loading a state while a game is saving to a 128 KB flash chip no longer writes the save into the wrong half of the chip.
- The cart insertion animation no longer stutters, and a large ROM still loading after the cart seats powers the screen on to a blank panel that brightens until the game appears.
- On Anbernics with a left stick, the stick works as the D-pad. Left Stick as D-Pad on the Gameplay page turns it off.
- `Labels/`, `Wallpapers/` and `Bezels/` each hold a `README.txt` with the sizes and formats they take, and the site's Shelf questions cover them too.
- On 640x480 devices a 640x480 wallpaper and a 640x480 bezel now show pixel for pixel. Both used to be scaled to 720x480 first. Bezels, including the default Game Boy and Game Boy Color ones, now reach the top and bottom of the screen.
- Brightness and Blue Light have their own rows: Settings → Screen → General on the shelf, and at the end of the in-game Screen page.
- One Palette row on the Game Boy screen page replaces the Palettes switch: Auto, then mGBA's 48 palettes. Every choice changes a running game at once, including Grayscale for plain monochrome, and SELECT + L2 / R2 step through the same list.
- slot no longer writes a full memory dump to the SD card when it crashes. The last 5 crash logs are kept.
- Power off and Restart write everything to the card before unloading the Wi-Fi driver, and give the driver 5 seconds, so a driver that hangs can no longer leave unsaved data behind.
- The resume state is not rewritten when nothing changed, and files a power cut left half-written are cleaned up at boot.
- The boot partition is only opened for writing when the boot logo changes.
- The card repair waits for a charge below 20% battery, and runs fsck until the card comes back clean instead of reporting a card it fixed as failed.
- The red card alarm no longer clears when an unrelated write succeeds, and a failed save state raises it too.
- Deleting a save state asks first: Y opens the question, X deletes and B keeps it.

## [1.7.0](https://github.com/slot-cfw/slot/releases/tag/v1.7.0)

- The slot, carts and shelf now have a skeuomorphic effect, with light and dark themes and bundled wallpapers. Huge thanks to Markus for this amazing work! (@MarkusMaribu)
- An in-game menu: tap MENU to pause the game behind it. A double tap still goes straight to States.
- Favorites: Y stars a cart onto its own shelf. (@diluno)
- A Recents shelf of the last 10 games, switched on from Settings -> General.
- slot remembers the shelf and cart at power off and boots back onto them.
- Per-platform bezels. Markus again! (@MarkusMaribu)
- On 4:3 panels the shelf fills the screen. (@diluno)
- Game Titles on the General page fades the shelf name into the selected game's name.
- A 1 frame run-ahead setting for GBA games on mGBA. (@454135431515)
- Wallpaper Tint darkens your own wallpaper on the shelf.
- GBA, GB and GBC each get their own Shader and Color Correction rows. (@paulocoe-creator)
- LCD3x is offered for GB and GBC games. (@paulocoe-creator)
- Game Boy stretch now properly only widens the picture.
- The backlight steps follow a curve, so the low-end goes dimmer. (@flo333)
- Holding a direction repeats it in menus, the clock and the shelf letter jump, but never in play.
- RG 34XX uses its own chords for brightness and the menu display. (@paulocoe-creator)
- The RG 28XX picture is turned the way BaseOS says.
- Restart no longer hangs on a black screen: the WiFi driver is unloaded first.
- Muted play keeps its frame rate. (@flo333)
- Fast-forward no longer stutters on frames that take longer than average.
- gpSP no longer crashes when a crowded boot left its JIT cache unmapped.
- Core options follow the platform that is playing.
- Card logs moved into a `Logs` folder, and the session log rotates. Card alarms are logged too.

## [1.6.0](https://github.com/slot-cfw/slot/releases/tag/v1.6.0)

- Runs on the RG 28XX: its panel is mounted portrait, so slot turns the picture onto it. (@GamerAnim)
- Pokémon Pinball: Ruby & Sapphire rumble. mGBA now sees the game's Game Boy Player check. You still need to turn rumble on in game settings.
- A red alarm shows when the SD card turns read-only or a save fails to write.
- A new shortcut for mute: SELECT + VOL+ / VOL-. The 34XX has a fake volume wheel so VOL+ + VOL- isn't possible.
- Game Boy cartridge clocks are kept in the .sav.
- The GBA cartridge clock keeps running on gpSP while the game is off.
- Large libraries now should boot faster, and the first frame shows sooner.
- Games start faster: resting on a cart reads its ROM ahead, so big ROMs no longer wait on the SD card when you insert them.
- Wallpapers are dealt from a shuffled deck, so none repeats until all have shown.
- PNG art is turned the way its EXIF orientation tag says.
- When slot crashes it logs where, and keeps that run's log in `crash/` to attach to a bug report.
- The BaseOS startup sound no longer leaves slot silent.
- A user defined `Config/bootlogo.bmp` will take precedence over the shipped one.
- Cart shell, core and video mode files are now `.txt` instead of `.ini`, so Chrome on Windows opens them. slot renames them on first boot.
- The grid shader's lines stay even on the RG 34XX and at fractional scales, and the dot shader no longer darkens a white screen as much.

## [1.5.0](https://github.com/slot-cfw/slot/releases/tag/v1.5.0)

- Rumble regression fixed.
- The boot logo is built to the size of the one BaseOS installed, so it fits every panel instead of only 720x480.
- Runs on the RG 35XXSP: the picture fills the 4:3 screen's width and a GBA SP bezel sits underneath while a game plays.
- Screen shaders chosen per platform: Off, LCD3x, Grid or Dot for GBA, and Off, Grid or Simpletex for Game Boy and Game Boy Color.
- SELECT + B / A in game steps back and forth through the screen shaders. A game's own soft reset that holds SELECT with A or B no longer reaches it; hold A on the carousel to start a game fresh instead.
- New settings: auto save on eject, turbo buttons and rewind can each be switched off.
- Settings are grouped into Screen and Gameplay pages, and every value wraps from the last choice to the first.
- Label art is cached on the card, so the shelf no longer stutters building cart faces. New labels are cached once at boot behind a Caching New Labels screen.
- Named palettes for Game Boy games: turn on GB Palettes in the Screen settings, then SELECT + L2 / R2 in game steps back and forth through mGBA's 48 palettes.
- The speaker no longer buzzes while nothing is playing. slot lets go of the audio device after 3 seconds of silence and takes it back when sound starts. Thanks to flo333 for finding it.

## [1.4.0](https://github.com/slot-cfw/slot/releases/tag/v1.4.0)

- The volume bar shows a headphones icon while they are plugged in.
- Speaker and headphones keep their own volume and mute, and switch the moment you plug / unplug.
- Settings moved from `System/` to a new `Config/` folder, so replacing `System/` on update no longer resets them. slot moves them on first boot.
- The quick menu and power menu wrap from the last item to the first, and back.

## [1.3.0](https://github.com/slot-cfw/slot/releases/tag/v1.3.0)

- The SP boots to a slot logo instead of BaseOS's. slot installs `System/bootlogo.bmp` on first run and keeps the original as `bootlogo.baseos.bmp`.

## [1.2.2](https://github.com/slot-cfw/slot/releases/tag/v1.2.2)

- Fix for hitch in games caused by autosave. The autosave now writes to the card in the background.

## [1.2.1](https://github.com/slot-cfw/slot/releases/tag/v1.2.1)

- Shell colors from Cart Studio now apply to games with accented names.
- Clear GBA carts no longer show their circuit board above the label.

## [1.2.0](https://github.com/slot-cfw/slot/releases/tag/v1.2.0)

- Hold X for turbo A and Y for turbo B.
- Carts on the shelf are larger, and shrink into the slot as they go in.
- Carts are drawn at their real proportions, so full label scans fit without cropping.
- Jumping a letter with Up or Down shows the letter in the slot.
- Saves now stick for games whose save is smaller than the core first reports, such as Golden Sun on mGBA.
- The seated cart no longer shows through the slot as a game starts.
- SELECT reaches the game as soon as it can no longer be the start of a shortcut.

## [1.1.0](https://github.com/slot-cfw/slot/releases/tag/v1.1.0)

- Fast-forward runs several game frames per refresh, so it is properly fast, and rewind no longer records while fast forwarding.
- The About label credits BaseOS.

## [1.0.0](https://github.com/slot-cfw/slot/releases/tag/v1.0.0)

- Game Boy and Game Boy Color, each on its own shelf. L1 and R1 switch shelves, and carts are drawn at their own size in their own plastics.
- Two cores, mGBA and gpSP. Press START on a cart to open it and swap the chip.
- Link play between two RG SPs over WiFi: the link cable and the Wireless Adapter for Pokémon trades and Advance Wars, mGBA's link mode for Mario Kart, and Game Boy link for Tetris.
- A quick menu on the shelf for fast forward speed and sound, rumble, color correction, the date and time, and About.
- Game Boy games stretch to fill the screen with L1 and go back with R1.
- The real BIOS boot animation plays when the card has one.
- Per-cart shell colors, set in `cart_shell.ini`.
- Up and Down jump through the shelf a letter at a time.
- Your own folder layout on the card is kept, and slot runs on upstream BaseOS.

## [0.1.1](https://github.com/slot-cfw/slot/releases/tag/v0.1.1)

- The game holds still behind the power menu.
- Rewind records at every speed and replays exactly what happened.

## [0.1.0](https://github.com/slot-cfw/slot/releases/tag/v0.1.0)

- First release: a GBA-only shelf of cartridges with an insert scrape and clunk.
- The game in the slot resumes on the next boot. Closing the lid sleeps and saves.
- Save states with a switcher, rewind, fast-forward, brightness, blue light and volume.
- A power menu on a held POWER, and an About label.
