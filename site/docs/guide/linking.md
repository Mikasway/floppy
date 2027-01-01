# Linking Up

Two devices running slot can link up like two Game Boys with a cable between them. Trade Pokémon, battle, or race in Mario Kart.

There's no cable. One device runs its own Wi-Fi network and the other joins it. You don't need to be connected to Wi-Fi.

!!! info "Two consoles link side by side"
    
    Linking two consoles does not work over the internet. Only a GBA game on gpSP can join a [friend who is not at home](#joining-a-friend-who-is-not-at-home), who plays on RetroArch over a private network.

## Linking

1. Both players open the same game.
2. Press <kbd>SELECT</kbd> + <kbd>MENU</kbd>.
3. One player picks Host, the other picks Join.

The host waits 30 seconds for the joiner to show up. The game may reload once while it gets ready for the link.

To unlink, press <kbd>SELECT</kbd> + <kbd>MENU</kbd> again and pick Unlink.

Closing the lid, powering off or ejecting also ends a link session.

## Linking with Kid Mode

A device in Kid Mode can't open the link menu.

When you host a game that's on the kid's card, an invite pops up on their screen with your nickname and the game. If only one shelf is open to them, it only does for a game on that shelf, [Kid Games](settings.md#kid-games) included. <kbd>A</kbd> joins and <kbd>B</kbd> is Not now.

A few gotchas to be aware of:

- Their device needs the same BIOS setup as yours.
- If you're running a different emulator, theirs switches to match for this link session.
- slot makes them a save state before the link starts. When the link ends, they're back in their own game.
- A device in Kid Mode can only join a link session.

## Which games can link

It depends on the game and the emulator.

### On mGBA

Game Boy, Game Boy Color and GBA games on mGBA link like a cable. The host sends its game over and both devices run the same thing in lockstep. That's how Mario Kart works.

While you're linked like this, the joining player is playing the host's game. Your own save and resume state on the joining device are left alone.

Both devices need the same BIOS setup. If one has a `gba_bios.bin` and the other doesn't, the link ends with "BIOS does not match".

### On gpSP

gpSP does the GBA link cable for Pokémon and both Advance Wars, and the wireless adapter for FireRed, LeafGreen and Emerald.

Trading Pokémon? Put the game on gpSP first with <kbd>START</kbd> on the shelf, on both devices.

Pokémon FireRed, LeafGreen and Emerald can switch between cable and wireless with <kbd>SELECT</kbd> on the link screen.

If slot says "Please switch to gpSP", the game needs the wireless adapter. Change the emulator with <kbd>START</kbd> on the shelf. See [Playing Games](playing.md).

## Playing with RetroArch on a computer

A GBA game on gpSP can also link with RetroArch on a computer in your home. This has only been tried against a stand-in for RetroArch so far, never with the real program, and never on a console.

On the computer, install:

1. RetroArch, up to date.
2. Its core "Nintendo - Game Boy Advance (gpSP)", from Online Updater → Core Downloader.
3. The same game file as the one on your card. Another version of the game, or a patched one, is refused.

Then:

1. Connect the console to the same home network as the computer, in Settings → Wi-Fi.
2. On the computer, open the game with gpSP and pick Netplay → Host → Start Netplay Host. Leave the netplay password empty. If the computer's firewall asks, allow RetroArch on your private network.
3. On the console, open the same game on gpSP, press <kbd>SELECT</kbd> + <kbd>MENU</kbd> and pick RetroArch.

slot looks for the computer by itself. If it finds nothing, or is refused twice in a row, it asks for the computer's address, like `192.168.1.20`, and remembers it. That computer is then tried first. Only addresses of your home network are accepted, and nothing goes through a server on the internet.

If you change the Mode with <kbd>SELECT</kbd> on the link screen, set Link Cable Connectivity to the same one in the gpSP core options on the computer.

To host on Floppy instead, first open the game in RetroArch with gpSP. Open the same game on Floppy and select **Host for RetroArch** on the link screen. While Floppy is waiting, choose Netplay → Connect to Netplay Host on the computer. Floppy waits up to three minutes. Enter the Wi-Fi address and port shown by Floppy. Both devices must be on the same local network. One guest can join. Your save follows the same rules as in any other link, below.

### Joining a friend who is not at home

A GBA game on gpSP can join a friend's RetroArch over a private network you both belong to, such as Tailscale. This has been measured on a computer with made-up packets, never with a real game, a real RetroArch or a console.

slot has no private network of its own. Your home network has to know the way to your friend's address, for instance through a router that is part of the private network.

1. Your friend hosts as in the steps [above](#playing-with-retroarch-on-a-computer), with the same game on gpSP.
2. On your card, write their address on one line in `Config/retroarch-guest.txt`: `100.64.1.20`, or `100.64.1.20:55435` if they changed the port.
3. Open the same game on gpSP, press <kbd>SELECT</kbd> + <kbd>MENU</kbd>, pick **Remote Friend** and press <kbd>A</kbd>.

Remote Friend is only there when the file holds a good address. If it does not, the reason shows under the RetroArch choice. slot only reaches out when you press <kbd>A</kbd>, opens no port for this, and never goes through a relay or a server.

Only IPv4 addresses of a home network, or from `100.64.0.0` to `100.127.255.255`, are accepted. Names and public addresses are not.

The farther away your friend is, the slower the link. When each side waits for the other's answer, the test counted about 32 exchanges a second with no distance, 14 with 40 ms there and back, and 6 with 120 ms. How a given game takes it is not known yet.

| Message | What to change in the file |
| --- | --- |
| retroarch-guest.txt: one short line | Keep the address alone, on a single line. |
| retroarch-guest.txt: not an address | Write four numbers, like `100.64.1.20`. |
| retroarch-guest.txt: wrong port | Use a port from 1 to 65535, or leave it out. |
| retroarch-guest.txt: IPv4 only | Use your friend's IPv4 address. |
| retroarch-guest.txt: not private | This address is out on the internet. Use the one from the private network. |
| retroarch-guest.txt: reserved | This address is not one of a single other device. |

## While you're linked

- The game keeps running behind menus. Pausing one device would freeze the other.
- Fast-forward, rewind, loading states and opening the state switcher are all disabled.
- A badge shows whether you're Hosting or Joined.
- If the other device goes quiet for 2 seconds, the link ends. slot says "The cable came loose" or "Lost the connection".
- If the other player ends the link, you'll see "Your friend unplugged".

## Your save during a link

- When the link starts, slot writes your save to the card and keeps a copy of it in `Backups/link`, in a folder named after the day. If a trade goes wrong, that copy is your save from before the link.
- While you're linked, a save you make in the game reaches the card within 5 seconds.
- When the link ends, slot writes your save and your resume state at once.
- If slot adds "Your save is safe" under the message, it has read your save back from the card. Without that line, the save could not be checked. A game with no save never shows it.
- Rewind starts from nothing after a link. You can't rewind back into a trade.
- Undoing a state load or a reset from before the link is no longer offered once you link.

slot never deletes the copies in `Backups/link`. Remove old ones from a computer when you no longer need them.

## Link messages

| Message | What happened |
| --- | --- |
| This device has no Wi-Fi | Wi-Fi hardware could not be detected. Ensure your device has Wi-Fi. |
| The radio did not come up, Check logs | Wi-Fi didn't start on this device. Try again. If it keeps happening, please file an issue on GitHub with `Logs/slot.log` attached. See [Troubleshooting](troubleshooting.md) for more steps. |
| No one joined, try again | The host waited and nobody joined, or Join found no host. |
| The cable came loose | A cable link dropped, while connecting or during play. |
| Lost the connection | A wireless adapter link dropped, while connecting or during play. |
| Your friend unplugged | The other player ended the link. |
| Your save is safe | Shown under one of the three messages above. slot wrote your save when the link ended and read it back from the card. |
| BIOS does not match | One device has a `gba_bios.bin` and the other doesn't. The link ends. |
| Please switch to mGBA | The game is on Gambatte, which can't link. Change the emulator with <kbd>START</kbd> on the shelf. |
| Please switch to gpSP | The game needs the wireless adapter, or only links on gpSP. |
| No link support | This game can't link on the emulator it's on. |
| Connect to your Wi-Fi first | RetroArch is reached over your home Wi-Fi, and the console is not on it. |
| No RetroArch at this address | Nothing answered. Check the address, that RetroArch is hosting, and the computer's firewall. |
| RetroArch asks for a password | slot can't send one. Empty the netplay password on the computer. |
| RetroArch is not on gpSP | The computer runs the game on another core. |
| The versions do not match | RetroArch or its gpSP core is too old or too new for this slot. Update both. |
| RetroArch has another game | The two game files are not the same. |
| RetroArch refused the link | Someone else already joined, or RetroArch turned the console away. |
| Link stopped: unreadable data | Too much of what the other side sent was not something gpSP sends. Update both and link again. |
