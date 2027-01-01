import type { Dir } from '@/lib/oldCard/folders'

export interface ListedGame {
  /** The name of its file without the extension, by which Floppy knows a game. */
  stem: string
  favorite: boolean
  /** When it was last played, as `20231105T183000`. Empty when it never was. */
  played: string
}

const ENTITIES: Record<string, string> = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'" }

function decoded(text: string): string {
  return text.replace(/&(?:#x([\da-f]{1,6})|#(\d{1,7})|(\w+));/gi, (whole, hex?: string, dec?: string, name?: string) => {
    if (name) return ENTITIES[name] ?? whole
    const code = hex ? parseInt(hex, 16) : Number(dec)
    return code > 0 && code <= 0x10ffff ? String.fromCodePoint(code) : whole
  })
}

/** What a game of a list says under `tag`, or nothing. */
export function value(game: string, tag: string): string {
  return decoded(new RegExp(`<${tag}>([^<]*)</${tag}>`).exec(game)?.[1] ?? '').trim()
}

/** The games a `gamelist.xml` says something of that Floppy keeps: a favorite, or a last time. */
export function readGamelist(xml: string): ListedGame[] {
  const games: ListedGame[] = []
  for (const [, game = ''] of xml.replace(/<!--[\s\S]*?-->/g, '').matchAll(/<game(?:\s[^>]*)?>([\s\S]*?)<\/game>/g)) {
    const path = value(game, 'path')
    const file = path.slice(path.lastIndexOf('/') + 1)
    const stem = file.replace(/(?<=.)\.[^.]*$/, '')
    const favorite = value(game, 'favorite').toLowerCase() === 'true'
    const played = /^\d{8}T\d{6}$/.exec(value(game, 'lastplayed'))?.[0] ?? ''
    // Some systems write the first day of 1970, or of all, for never.
    const once = played > '19700102' ? played : ''
    // A name of two lines would be two games in a list.
    // eslint-disable-next-line no-control-regex
    if (stem && !/[\u0000-\u001f]/.test(stem) && (favorite || once)) games.push({ stem, favorite, played: once })
  }
  return games
}

/** The lists of Floppy these make: the favorites in their order, the last played first. */
export function floppyLists(lists: { dir: Dir; games: ListedGame[] }[]): { favorites: string; recents: string } {
  const all = lists.flatMap(({ dir, games }) => games.map((game) => ({ ...game, line: `${dir.toLowerCase()}/${game.stem}\n` })))
  const lines = (games: typeof all) => [...new Set(games.map(({ line }) => line))].join('')
  return {
    favorites: lines(all.filter(({ favorite }) => favorite)),
    recents: lines(all.filter(({ played }) => played).sort((a, b) => (a.played < b.played ? 1 : a.played > b.played ? -1 : 0))),
  }
}
