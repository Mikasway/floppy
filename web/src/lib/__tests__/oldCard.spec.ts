import { describe, expect, it } from 'vitest'
import { consoleOf, consolesOf, DIRS } from '@/lib/oldCard/folders'
import { find } from '@/lib/oldCard/find'
import { floppyLists, readGamelist } from '@/lib/oldCard/gamelist'

const card = (...paths: string[]) => paths.map((path) => ({ path: `E:/${path}`, size: 8 }))
const taken = (...paths: string[]) => {
  const { kind, saves, left } = find(card(...paths))
  return { kind, saves: saves.map(({ from, to }) => `${from.slice(3)} > ${to}`), left }
}
const to = (...paths: string[]) => find(card(...paths)).saves.map((s) => s.to)

describe('the folders of an old card', () => {
  it('knows a console by the names other systems give it, whatever the case', () => {
    for (const dir of DIRS) expect(consoleOf(dir.toLowerCase())).toBe(dir)
    expect(['psx', 'Mega Drive', 'megadrive', 'FC', 'SFC', 'Game Boy Color (GBC)', 'Nintendo - Game Boy Advance'].map(consoleOf))
      .toEqual(['PS1', 'MD', 'MD', 'NES', 'SNES', 'GBC', 'GBA'])
    expect(['nds', 'neogeo', 'ports', 'bios', 'constructor', ''].map(consoleOf)).toEqual(Array(6).fill(undefined))
  })

  it('knows the consoles of an emulator', () => {
    expect(consolesOf('mGBA')).toEqual(['GB', 'GBC', 'GBA'])
    expect(consolesOf('Snes9x')).toEqual(['SNES'])
    expect(consolesOf('constructor')).toEqual([])
  })
})

describe('the card of another Floppy', () => {
  it('gives its saves and its lists, and nothing else', () => {
    const found = find(card(
      'Games/GBA/Emerald.gba', 'Saves/GBA/Emerald.sav', 'Saves/SNES/Zelda.srm', 'Saves/NEOGEO/mslug/card.bin',
      'Saves/PSP/SAVEDATA/ULUS1/DATA.BIN', 'Config/favorites.txt', 'Config/finished.txt', 'Config/recents.txt',
      'Config/played.txt', 'Config/status.txt', 'Config/slot.state', 'Config/wifi.conf', 'States/GBA/Emerald.state', 'BIOS/gba_bios.bin',
    ))
    expect(found.kind).toBe('floppy')
    expect(found.saves.map((s) => s.to)).toEqual(['Saves/GBA/Emerald.sav', 'Saves/SNES/Zelda.srm', 'Saves/NEOGEO/mslug/card.bin', 'Saves/PSP/SAVEDATA/ULUS1/DATA.BIN'])
    expect(found.lists.map((l) => l.to)).toEqual(['Config/favorites.txt', 'Config/finished.txt', 'Config/recents.txt', 'Config/played.txt', 'Config/status.txt'])
    expect([found.gamelists, found.left]).toEqual([[], 0])
  })

  it('leaves the achievements, the settings of the PSP and files half written', () => {
    expect(taken('Config/a', 'Saves/RetroAchievements/user/1.json', 'Saves/PSP/SYSTEM/ppsspp.ini', 'Saves/GBA/A.sav.tmp', 'Saves/GBA/B.sav'))
      .toEqual({ kind: 'floppy', saves: ['Saves/GBA/B.sav > Saves/GBA/B.sav'], left: 0 })
  })

  it('takes both files of a game, which Floppy chooses between', () => {
    expect(to('Games/x', 'Saves/GBA/A.sav', 'Saves/GBA/A.srm')).toEqual(['Saves/GBA/A.sav', 'Saves/GBA/A.srm'])
  })
})

describe('the card of another system', () => {
  it('finds a save beside its game, at the root or under roms', () => {
    expect(taken('gba/Emerald.gba', 'gba/Emerald.srm', 'roms/snes/Zelda.sfc', 'roms/snes/hacks/Zelda.sav')).toEqual({
      kind: 'other', left: 0, saves: ['gba/Emerald.srm > Saves/GBA/Emerald.srm', 'roms/snes/hacks/Zelda.sav > Saves/SNES/Zelda.sav'],
    })
  })

  it('takes the extension of the game off the name of the save, and nothing else', () => {
    expect(to('gba/Emerald.gba.sav', 'gba/Dr. Mario.sav', 'gba/Mr.Driller.srm')).toEqual(['Saves/GBA/Emerald.sav', 'Saves/GBA/Dr. Mario.sav', 'Saves/GBA/Mr.Driller.srm'])
  })

  it('asks the games of the card which console a save of an emulator is of', () => {
    expect(taken('roms/gb/Tetris.gb', 'roms/gba/Fusion.zip', 'saves/mGBA/Tetris.srm', 'saves/mGBA/Fusion.srm', 'saves/mGBA/Lost.srm')).toEqual({
      kind: 'other', left: 1, saves: ['saves/mGBA/Tetris.srm > Saves/GB/Tetris.srm', 'saves/mGBA/Fusion.srm > Saves/GBA/Fusion.srm'],
    })
    expect(taken('roms/gb/Both.gb', 'roms/gba/Both.gba', 'saves/mGBA/Both.srm')).toMatchObject({ saves: [], left: 1 })
  })

  it('takes neither of two saves for one game, whatever the case or the extension', () => {
    expect(taken('gba/Emerald.srm', 'saves/gba/emerald.sav', 'saves/gba/Fusion.sav')).toEqual({
      kind: 'other', left: 2, saves: ['saves/gba/Fusion.sav > Saves/GBA/Fusion.sav'],
    })
  })

  it('takes a PSP save with all its folder, and none of two that differ in place', () => {
    expect(to('PSP/SAVEDATA/ULUS1/DATA.BIN', 'PSP/SAVEDATA/ULUS1/ICON0.PNG', 'PSP/SAVEDATA/loose.bin'))
      .toEqual(['Saves/PSP/SAVEDATA/ULUS1/DATA.BIN', 'Saves/PSP/SAVEDATA/ULUS1/ICON0.PNG'])
    expect(to('saves/PPSSPP/PSP/SAVEDATA/ULUS1/DATA.BIN')).toEqual(['Saves/PSP/SAVEDATA/ULUS1/DATA.BIN'])
    expect(taken('PSP/SAVEDATA/ULUS1/A', 'saves/PSP/SAVEDATA/ulus1/B')).toMatchObject({ saves: [], left: 2 })
  })

  it('counts the saves it does not take, and only those', () => {
    expect(taken('gba/A.sav', 'gba/A.rtc', 'nds/B.dsv', 'neogeo/C.srm', 'ps1/D.mcr', 'lists/E.lpl', 'gba/F.png', 'music/G.mp3').left).toBe(5)
  })

  it('looks in no copy, state or hidden file, but takes a game named so', () => {
    expect(taken('gba/.A.sav', 'gba/._B.sav', 'backups/gba/C.sav', 'gba/states/D.sav', '$RECYCLE.BIN/gba/E.sav', 'gba/Backup Hero.sav'))
      .toEqual({ kind: 'other', left: 0, saves: ['gba/Backup Hero.sav > Saves/GBA/Backup Hero.sav'] })
  })

  it('knows the lists of its consoles', () => {
    expect(find(card('roms/gba/gamelist.xml', 'gamelist.xml', 'roms/nds/gamelist.xml'))).toMatchObject({
      kind: 'other', gamelists: [{ from: 'E:/roms/gba/gamelist.xml', dir: 'GBA' }],
    })
  })
})

describe('what is chosen', () => {
  const chosen = (...paths: string[]) => find(paths.map((path) => ({ path, size: 1 }))).saves.map((s) => s.to)

  it('may be a drive, a folder with a card in it, or its saves alone', () => {
    expect(chosen('E:/gba/A.sav')).toEqual(['Saves/GBA/A.sav'])
    expect(chosen('/gba/A.sav', '/b.txt')).toEqual(['Saves/GBA/A.sav'])
    expect(chosen('backup of my card/gba/A.sav')).toEqual(['Saves/GBA/A.sav'])
    expect(chosen('Saves/GBA/A.sav', 'Saves/SNES/B.srm')).toEqual(['Saves/GBA/A.sav', 'Saves/SNES/B.srm'])
    expect(chosen('saves/Snes9x/B.srm')).toEqual(['Saves/SNES/B.srm'])
    // A browser that would leave the drive out.
    expect(chosen('gba/A.sav', 'snes/B.srm')).toEqual(['Saves/GBA/A.sav', 'Saves/SNES/B.srm'])
  })

  it('may have nothing', () => {
    const nothing = { kind: 'none', saves: [], lists: [], gamelists: [], left: 0 }
    expect(find([])).toEqual(nothing)
    expect(find(card('photos/a.jpg', 'gba/A.gba'))).toEqual(nothing)
  })
})

describe('what the console would refuse', () => {
  it('never goes in the bag: one such file would have it refused whole', () => {
    const big = { path: 'E:/gba/Big.sav', size: 64 * 1024 ** 2 + 1 }
    const empty = { path: 'E:/gba/Empty.sav', size: 0 }
    expect(find([big, empty, ...card('gba/what?.sav', 'gba/end .sav', `gba/${'é'.repeat(200)}.sav`, 'gba/Good.sav')]))
      .toMatchObject({ saves: [{ to: 'Saves/GBA/Good.sav' }], left: 4 })
  })

  it('is held to the number of files of a bag', () => {
    const found = find(card(...Array.from({ length: 20_100 }, (_, i) => `gba/${i}.sav`)))
    expect([found.saves.length, found.left]).toEqual([19_990, 110])
  })
})

describe('gamelist.xml', () => {
  const xml = `<?xml version="1.0"?><gameList>
    <folder><path>./hacks</path><favorite>true</favorite></folder>
    <game><path>./Emerald.gba</path><name>Pokémon</name><favorite>true</favorite><lastplayed>20240102T000000</lastplayed></game>
    <game id="3"><path>./hacks/Dr. Mario &amp; Co&#39;s.zip</path><lastplayed>20250102T000000</lastplayed></game>
    <game><path>./Never.gba</path><lastplayed>19700101T010000</lastplayed><favorite>false</favorite></game>
    <!-- <game><path>./Old.gba</path><favorite>true</favorite></game> -->
    <game><path>./Plain.gba</path></game><game><favorite>true</favorite></game></gameList>`

  it('says the favorites and the last time of each game', () => {
    expect(readGamelist(xml)).toEqual([
      { stem: 'Emerald', favorite: true, played: '20240102T000000' },
      { stem: "Dr. Mario & Co's", favorite: false, played: '20250102T000000' },
    ])
  })

  it('makes the lists of Floppy, the last played first whatever its console', () => {
    const gb = [{ stem: 'Tetris', favorite: true, played: '20240601T000000' }]
    expect(floppyLists([{ dir: 'GBA', games: readGamelist(xml) }, { dir: 'GB', games: gb }])).toEqual({
      favorites: 'gba/Emerald\ngb/Tetris\n',
      recents: "gba/Dr. Mario & Co's\ngb/Tetris\ngba/Emerald\n",
    })
  })

  it('cannot put two games in one line of a list', () => {
    expect(readGamelist('<game><path>./A&#10;gba/B.gba</path><favorite>true</favorite></game>').map((g) => g.stem)).toEqual(['B'])
    expect(readGamelist('<game><path>./A&#10;B.gba</path><favorite>true</favorite></game>')).toEqual([])
  })
})
