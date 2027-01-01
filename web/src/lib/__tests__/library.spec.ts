import { describe, expect, it } from 'vitest'
import { consoleOf, shelvesOf } from '@/lib/library/folders'
import { cleanAbout, readLibrary } from '@/lib/library/gamelist'
import { match, type Mine, type Offer } from '@/lib/library/match'
import { Media } from '@/lib/library/media'
import { isPicture, readFolder } from '@/lib/library/read'
import { fitted } from '@/lib/shrink'

const list = (...games: string[]) => `<?xml version="1.0"?>\n<gameList>${games.map((game) => `<game>${game}</game>`).join('\n')}</gameList>`
const stems = (xml: string) => readLibrary(xml)?.map(({ stem }) => stem)

describe('the folders of a library', () => {
  it('knows every system of the console by the names others give it', () => {
    expect(['snes', 'Genesis', 'psx', 'fds', 'nds', 'neogeo', 'tic-80', 'ports', 'gb'].map(consoleOf)).toEqual(['SNES', 'MD', 'PS1', 'NES', 'NDS', 'NEOGEO', 'TIC80', 'PORTS', 'GB'])
    expect(['n64', 'constructor', ''].map(consoleOf)).toEqual([undefined, undefined, undefined])
    expect(shelvesOf('GBC')).toEqual(['GBC', 'GB'])
  })
})

describe('a list of games', () => {
  it('tells of a game by its file, and of its pictures by what they show', () => {
    const xml = list('<path>./sub/Zelda &amp; Co (USA).sfc</path><desc>A hero.\n\nTwo &lt;worlds&gt;.</desc><image>./i.png</image><thumbnail>./t.png</thumbnail><marquee>./m.png</marquee>')
    expect(readLibrary(xml)).toEqual([{
      path: './sub/Zelda & Co (USA).sfc', stem: 'Zelda & Co (USA)', about: 'A hero.\n\nTwo <worlds>.',
      pictures: { logo: ['./m.png'], box: ['./t.png'], title: [], image: ['./i.png'] },
    }])
  })

  it('is left out when it declares anything of its own', () => {
    expect(readLibrary('<!DOCTYPE x [<!ENTITY a "aaaa">]><gameList><game><path>./A.sfc</path></game></gameList>')).toBeNull()
    expect(readLibrary('<!entity a "b"><game><path>./A.sfc</path></game>')).toBeNull()
  })

  it('gives the games written whole when it was cut', () => {
    expect(stems('<gameList><game><path>./A.sfc</path></game><game id="2"><path>./B.sfc</path></game><game><path>./C.sf')).toEqual(['A', 'B'])
    expect(stems('<gameList><game><path>./C.sfc</path><game><path>./A.sfc</path></game>')).toEqual(['A'])
  })

  it('skips what is commented out, has no name, or has one no card can store', () => {
    expect(stems(`<!-- <game><path>./Old.sfc</path></game> -->${list('<path></path>', '<name>x</name>', `<path>./${'a'.repeat(1100)}.sfc</path>`, '<path>./a&#10;b.sfc</path>', '<path>.\\Win.sfc</path>')}`)).toEqual(['Win'])
  })

  it('is read in one pass, whatever is in it', () => {
    const begun = performance.now()
    for (const part of ['<game>', '<!--', '<game><path>']) readLibrary(part.repeat(1_000_000))
    expect(performance.now() - begun).toBeLessThan(5000)
  })

  it('cuts a description to what the console takes, never inside a letter', () => {
    const cut = cleanAbout('é'.repeat(5000))
    expect([cut.length, cut.includes('\ufffd')]).toEqual([4096, false])
    expect(cleanAbout('a'.repeat(8192))).toHaveLength(8192)
    expect(cleanAbout('x' + 'é'.repeat(4096))).toBe('x' + 'é'.repeat(4095))
    expect(cleanAbout('\ufeff A\r\nB\u0000\u001b \n')).toBe('A\nB')
  })
})

describe('the pictures of a library', () => {
  const found = (paths: string[], said: string, at = 'lib/roms/snes/gamelist.xml', dir = 'SNES', path = './A.sfc') =>
    new Media(paths).of({ path, stem: 'A', about: '', pictures: { logo: [], box: [], title: [], image: said ? [said] : [] } }, at, dir).map((one) => one.path)

  it('are only ever files that were chosen', () => {
    expect(found(['lib/roms/snes/images/a.png'], './images/A.png')).toEqual(['lib/roms/snes/images/a.png'])
    for (const said of ['../nes/images/a.png', './../../snes/images/a.png', '/etc/passwd', 'http://x/a.png', './images/b.png']) {
      expect(found(['lib/roms/snes/images/a.png', 'lib/roms/nes/images/a.png'], said), said).toEqual([])
    }
  })

  it('are known by the end of an address of another computer', () => {
    const paths = ['lib/downloaded_images/snes/a.png', 'lib/downloaded_images/nes/a.png']
    for (const said of ['~/.emulationstation/downloaded_images/snes/a.png', '/home/pi/downloaded_images/snes/a.png', 'C:/es/snes/a.png']) {
      expect(found(paths, said), said).toEqual([paths[0]])
    }
  })

  it('are never those of another system, nor one of two that could be meant', () => {
    expect(found(['lib/roms/nes/images/a.png'], './images/a.png', 'lib/gamelists/snes/gamelist.xml')).toEqual([])
    expect(found(['x/snes/a.png', 'y/snes/a.png'], '~/snes/a.png')).toEqual([])
    expect(found(['lib/roms/snes/a.png', 'old/roms/snes/a.png'], './a.png')).toEqual(['lib/roms/snes/a.png'])
  })

  it('are found where a system keeps them without a word', () => {
    const paths = ['e/downloaded_media/snes/covers/sub/A.jpg', 'e/downloaded_media/snes/screenshots/sub/A.png', 'e/downloaded_media/nes/covers/sub/A.png']
    expect(found(paths, '', 'e/gamelists/snes/gamelist.xml', 'SNES', './sub/A.sfc')).toEqual(paths.slice(0, 2))
  })

  it('are a logo first for a handheld, a box for the others, a title for the PSP', () => {
    const paths = ['l', 'b', 't', 'i'].flatMap((name) => ['gba', 'snes', 'psp', 'gg'].map((dir) => `r/${dir}/${name}.png`))
    const first = (folder: string, dir: string) => new Media(paths).of(
      { path: './A', stem: 'A', about: '', pictures: { logo: ['./l.png'], box: ['./b.png'], title: ['./t.png'], image: ['./i.png'] } }, `r/${folder}/gamelist.xml`, dir,
    ).map(({ path, logo }) => path.slice(-5, -4) + (logo ? '*' : '')).join('')
    expect([first('gba', 'GBA'), first('snes', 'SNES'), first('psp', 'PSP'), first('gg', 'GG')]).toEqual(['l*bi', 'bi', 'ti', 'bi'])
  })

  it('are told by their first bytes, not by their name', () => {
    const bytes = (text: string) => Uint8Array.from(text, (c) => c.charCodeAt(0))
    expect(['\x89PNG\r\n\x1a\n....', '\xff\xd8\xff\xe0', 'RIFF1234WEBP'].map((t) => isPicture(bytes(t)))).toEqual([true, true, true])
    expect(['GIF89a', '<svg xmlns=', 'RIFF1234WAVE', ''].map((t) => isPicture(bytes(t)))).toEqual([false, false, false, false])
  })

  it('are made smaller, never bigger, and keep their shape', () => {
    expect([fitted(2048, 1024, 1024), fitted(100, 50, 1024), fitted(9000, 1, 1024)]).toEqual([[1024, 512], [100, 50], [1024, 1]])
  })
})

describe('the lists past what a library may weigh', () => {
  const file = (text: string, size = text.length) => Object.defineProperty(new File([text], 'gamelist.xml'), 'size', { value: size })

  it('are left whole and counted', async () => {
    const one = list('<path>./A.sfc</path>')
    const read = await readFolder(new Map([
      ['r/snes/gamelist.xml', file(one)], ['r/nes/gamelist.xml', file(one, 16 * 1024 ** 2 + 1)], ['r/gba/gamelist.xml', file(`<!DOCTYPE a>${one}`)],
      ['r/n64/gamelist.xml', file(one)], ['r/md/gamelist.xml', file(list(...Array(20_000).fill('<path>./A.md</path>')))], ['gamelist.xml', file(one)],
    ]))
    expect([read.offers.map(({ dir }) => dir), read.leftLists]).toEqual([['SNES'], 3])
    const many = await readFolder(new Map(Array.from({ length: 66 }, (_, i) => [`r${i}/snes/gamelist.xml`, file(one)])))
    expect([many.offers.length, many.leftLists]).toEqual([64, 2])
  })
})

describe('the games of a library and those of the console', () => {
  const offer = (dir: string, stem: string, more: Partial<Offer> = {}): Offer => ({ dir, stem, about: 'x', pictures: [], ...more })
  const mine = (tag: string, name: string): Mine => ({ tag, id: 0, rom: `${name}.rom`, name, hasArt: false, hasAbout: false })
  const seen = (offers: Offer[], games: Mine[]) => {
    const { sure, twins, absent } = match(offers, games)
    const said = (pairs: typeof sure) => pairs.map(({ offer, game }) => `${offer.stem} > ${game.tag}/${game.name}`)
    return [said(sure), said(twins), absent]
  }

  it('are the same by their file name, whatever the case, on either shelf of a handheld', () => {
    expect(seen([offer('SNES', 'zelda (usa)'), offer('GBC', 'Tetris'), offer('GBA', 'Film'), offer('NES', 'Tetris')], [mine('SNES', 'Zelda (USA)'), mine('GB', 'Tetris'), mine('GBAV', 'Film')]))
      .toEqual([['zelda (usa) > SNES/Zelda (USA)', 'Tetris > GB/Tetris', 'Film > GBAV/Film'], [], 1])
  })

  it('may be the same by their title, when no other could be', () => {
    expect(seen([offer('SNES', 'Pokémon: Red (USA) (Rev 1)')], [mine('SNES', 'Pokemon - Red (France)')])).toEqual([[], ['Pokémon: Red (USA) (Rev 1) > SNES/Pokemon - Red (France)'], 0])
    expect(seen([offer('SNES', 'A (USA)'), offer('SNES', 'A (Japan)')], [mine('SNES', 'A (France)')])).toEqual([[], [], 2])
    expect(seen([offer('SNES', 'A (USA)')], [mine('SNES', 'A (France)'), mine('SNES', 'A (Europe)')])).toEqual([[], [], 1])
    expect(seen([offer('SNES', 'A (USA)')], [mine('NES', 'A (France)')])).toEqual([[], [], 1])
    expect(seen([offer('SNES', '!!!')], [mine('SNES', '???')])).toEqual([[], [], 1])
  })

  it('are one when two lists tell of it, each with what it has', () => {
    const { sure } = match([offer('MD', 'Sonic', { about: '' }), offer('MD', 'sonic', { pictures: [{ path: 'p', logo: false }] })], [mine('MD', 'Sonic')])
    expect(sure.map(({ offer }) => [offer.about, offer.pictures.length])).toEqual([['x', 1]])
  })
})
