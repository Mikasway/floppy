import { consoleOf as savesConsoleOf } from '@/lib/oldCard/folders'

/** The systems Floppy keeps apart from the old cards: they have no save in one file. */
const OTHERS = new Map(Object.entries({
  nds: 'NDS', ds: 'NDS', 'nintendo ds': 'NDS',
  neogeo: 'NEOGEO', 'neo geo': 'NEOGEO',
  dc: 'DC', dreamcast: 'DC', 'sega dreamcast': 'DC', 'sega - dreamcast': 'DC',
  tic80: 'TIC80', 'tic-80': 'TIC80',
  ports: 'PORTS',
}))

/** The system of a folder of a library, as the console calls it. */
export const consoleOf = (folder: string): string | undefined => savesConsoleOf(folder) ?? OTHERS.get(folder.toLowerCase())

/** Where the games of a system may be on the console, the likeliest first: it has two shelves for some. */
export function shelvesOf(dir: string): string[] {
  if (dir === 'GB') return ['GB', 'GBC']
  if (dir === 'GBC') return ['GBC', 'GB']
  return dir === 'GBA' ? ['GBA', 'GBAV'] : [dir]
}

/** The systems whose label takes a logo on a plain ground, when the library has one. */
export const TAKES_LOGO = ['GB', 'GBC', 'GBA', 'GBAV']
