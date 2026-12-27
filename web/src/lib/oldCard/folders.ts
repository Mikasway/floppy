/** The consoles whose saves are taken from the card of another system, by the folder Floppy keeps them in. */
export const DIRS = ['GB', 'GBC', 'GBA', 'NES', 'SNES', 'MD', 'SMS', 'GG', 'PS1', 'PSP'] as const
export type Dir = (typeof DIRS)[number]

/** What the other systems call their folders, beside Floppy's own names. */
const NAMES: Record<Dir, string[]> = {
  GB: ['gameboy', 'game boy', 'nintendo game boy', 'nintendo - game boy'],
  GBC: ['gameboycolor', 'gameboy color', 'game boy color', 'nintendo game boy color', 'nintendo - game boy color'],
  GBA: ['gameboyadvance', 'gameboy advance', 'game boy advance', 'nintendo game boy advance', 'nintendo - game boy advance'],
  NES: ['fc', 'famicom', 'fds', 'nintendo nes - famicom', 'nintendo entertainment system', 'nintendo - nintendo entertainment system', 'nintendo - family computer disk system'],
  SNES: ['sfc', 'snesna', 'super famicom', 'superfamicom', 'super nintendo', 'nintendo snes - sfc', 'super nintendo entertainment system', 'nintendo - super nintendo entertainment system'],
  MD: ['gen', 'genesis', 'megadrive', 'megadrivejp', 'mega drive', 'sega genesis', 'sega mega drive - genesis', 'sega - mega drive - genesis'],
  SMS: ['ms', 'mastersystem', 'master system', 'sega master system', 'sega - master system - mark iii'],
  GG: ['gamegear', 'game gear', 'sega game gear', 'sega - game gear'],
  PS1: ['ps', 'psx', 'playstation', 'sony playstation', 'sony - playstation'],
  PSP: ['playstation portable', 'sony playstation portable', 'sony - playstation portable'],
}

/** The consoles of each emulator that keeps its saves in a folder of its own name. */
const CORES = new Map<string, Dir[]>(Object.entries({
  mgba: ['GB', 'GBC', 'GBA'], gpsp: ['GBA'], 'vba-m': ['GB', 'GBC', 'GBA'], 'vba next': ['GBA'],
  gambatte: ['GB', 'GBC'], sameboy: ['GB', 'GBC'], gearboy: ['GB', 'GBC'], tgbdual: ['GB', 'GBC'],
  nestopia: ['NES'], fceumm: ['NES'], quicknes: ['NES'], mesen: ['NES'],
  snes9x: ['SNES'], 'snes9x 2002': ['SNES'], 'snes9x 2005': ['SNES'], 'snes9x 2005 plus': ['SNES'], 'snes9x 2010': ['SNES'],
  bsnes: ['SNES'], 'beetle supafaust': ['SNES'], 'mednafen supafaust': ['SNES'], 'chimerasnes': ['SNES'],
  'genesis plus gx': ['MD', 'SMS', 'GG'], picodrive: ['MD', 'SMS', 'GG'], gearsystem: ['SMS', 'GG'], smsplus: ['SMS', 'GG'], 'sms plus gx': ['SMS', 'GG'],
  'pcsx-rearmed': ['PS1'], pcsx_rearmed: ['PS1'], swanstation: ['PS1'], duckstation: ['PS1'], 'beetle psx': ['PS1'], 'beetle psx hw': ['PS1'],
  ppsspp: ['PSP'],
}))

const GAMES: Record<Dir, string[]> = {
  GB: ['gb', 'gbc'], GBC: ['gb', 'gbc'], GBA: ['gba'],
  NES: ['nes', 'fds', 'unf', 'unif'], SNES: ['sfc', 'smc', 'swc', 'fig'],
  MD: ['md', 'gen', 'smd', 'bin', '68k', 'sgd'], SMS: ['sms'], GG: ['gg'],
  PS1: ['cue', 'chd', 'm3u', 'pbp', 'iso', 'bin', 'img'], PSP: ['iso', 'cso', 'pbp', 'chd'],
}

const known = new Map<string, Dir>(DIRS.flatMap((dir) => [dir.toLowerCase(), ...NAMES[dir]].map((name) => [name, dir] as const)))

/** The console of a folder, by its name. `Game Boy (GB)` is told by what is between the brackets. */
export function consoleOf(folder: string): Dir | undefined {
  const name = folder.toLowerCase()
  return known.get(name) ?? known.get(/\(([^()]+)\)$/.exec(name)?.[1] ?? '')
}

/** The consoles whose saves a folder of `saves` may hold: a console's own, or an emulator's. */
export function consolesOf(folder: string): Dir[] {
  const dir = consoleOf(folder)
  return dir ? [dir] : (CORES.get(folder.toLowerCase()) ?? [])
}

/** Whether a file with this extension is a game of that console, zipped or not. */
export const isGame = (dir: Dir, ext: string) => ext === 'zip' || ext === '7z' || GAMES[dir].includes(ext)
