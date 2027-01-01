import { consoleOf, consolesOf, isGame, type Dir } from '@/lib/oldCard/folders'

export interface CardFile {
  /** From the folder that was chosen, its own name first, as `webkitRelativePath` has it. */
  path: string
  size: number
}

export interface Found {
  kind: 'floppy' | 'other' | 'none'
  /** Each save with its place on a card of Floppy. */
  saves: { from: string; to: string }[]
  /** The lists of a card of Floppy, taken as they are. */
  lists: { from: string; to: string }[]
  /** Where the other systems note the favorites and the last games of a console. */
  gamelists: { from: string; dir: Dir }[]
  /** Saves and lists that were seen, and are not taken. */
  left: number
}

/** What the console takes in one bag. One file more would have it refuse them all. */
const MAX_SAVE = 64 * 1024 ** 2
const MAX_LIST = 16 * 1024 ** 2
const MAX_FILES = 19_990
const MAX_PATH = 400

const LISTS = ['favorites.txt', 'finished.txt', 'recents.txt', 'played.txt', 'status.txt']
/** Never looked into, nor counted: copies, states, and what a computer leaves. */
const SKIPPED = /^(_.*|(sync-)?backup.*|states|savestates|system volume information|lost\.dir)$/i
const HIDDEN = /^[.$]/
/** Folders that only hold others. */
const HOLDER = /^(userdata|retroarch|roms|saves)$/i
/** What a save is called, one Floppy reads or not. */
const SAVE = /\.(sav|srm|rtc|dsv|mcr)$/i
/** Files that were being written when the power went. */
const UNFINISHED = /\.(tmp|new|part)$/i

/** Whether any card can store the name: the console refuses the whole bag for one it cannot. */
const storable = (name: string) =>
  // eslint-disable-next-line no-control-regex
  name !== '' && !/[ .]$| \.[^.]*$|[\\/:*?"<>|\u0000-\u001f\u007f-\u009f]/.test(name)

const last = (path: string[]) => path[path.length - 1]!
const bytes = (text: string) => new TextEncoder().encode(text).length

function split(name: string): [stem: string, ext: string] {
  const dot = name.lastIndexOf('.')
  return dot > 0 ? [name.slice(0, dot), name.slice(dot + 1).toLowerCase()] : [name, '']
}

interface Seen {
  from: string
  size: number
  /** The path from the root of the card. */
  at: string[]
}

/** The files from the root of the card, without the name of the folder that was chosen: a drive gives `E:`. */
function rooted(files: CardFile[]): Seen[] {
  const first = (path: string) => path.slice(0, path.indexOf('/') + 1)
  const chosen = files.length ? first(files[0]!.path) : ''
  // `saves` chosen on its own still says what it holds.
  const cut = files.every(({ path }) => first(path) === chosen) && !HOLDER.test(chosen.slice(0, -1)) ? chosen.length : 0
  return files
    .map(({ path, size }) => ({ from: path, size, at: path.slice(cut).split('/') }))
    .filter(({ at }) => !at.some((name, i) => HIDDEN.test(name) || (i < at.length - 1 && SKIPPED.test(name))))
}

/** The saves that go to one place: those of one game, from one folder. */
interface Group {
  sources: Set<string>
  files: { from: string; to: string }[]
}

class Taken {
  private readonly groups = new Map<string, Group>()
  left = 0

  /** `game` tells one save from another, and `source` where on the old card it is. */
  add(file: Seen, to: string, game: string, source: string) {
    // An empty save is one a game never wrote.
    if (!file.size) return
    if (file.size > MAX_SAVE || bytes(to) > MAX_PATH || !to.split('/').every(storable)) {
      this.left++
      return
    }
    const key = game.toLowerCase()
    const group = this.groups.get(key) ?? { sources: new Set(), files: [] }
    group.sources.add(source)
    group.files.push({ from: file.from, to })
    this.groups.set(key, group)
  }

  /** The saves with one source. Of two for one game, nothing says which is the good one. */
  saves(): Found['saves'] {
    const out: Found['saves'] = []
    for (const { sources, files } of this.groups.values()) {
      // To a card, two names that differ by case are one.
      const alone = sources.size === 1 && new Set(files.map(({ to }) => to.toLowerCase())).size === files.length
      // Whole or not at all.
      if (alone && out.length + files.length <= MAX_FILES) out.push(...files)
      else this.left += files.length
    }
    return out
  }
}

function onFloppy(files: Seen[]): Found {
  const taken = new Taken()
  const lists: Found['lists'] = []
  for (const file of files) {
    const [top, name = '', ...rest] = file.at
    const list = name.toLowerCase()
    if (top!.toLowerCase() === 'config' && !rest.length && LISTS.includes(list) && file.size) {
      lists.push({ from: file.from, to: `Config/${list}` })
    }
    if (top!.toLowerCase() !== 'saves' || !rest.length || UNFINISHED.test(last(rest))) continue
    // The achievements stay with their account, and a PSP keeps its own settings beside its saves.
    const folders = rest.length > 1 && rest[0]!.toLowerCase() === 'savedata'
    if (/^retroa/i.test(name) || (name.toLowerCase() === 'psp' && !folders)) continue
    const game = rest.length === 1 ? rest[0]! : rest.slice(0, folders ? 2 : 1).join('/')
    taken.add(file, `Saves/${name}/${rest.join('/')}`, `${name}/${game}`, 'saves')
  }
  const saves = taken.saves()
  return { kind: saves.length || lists.length ? 'floppy' : 'none', saves, lists, gamelists: [], left: taken.left }
}

/** The path below the folders that only hold others, and whether one of them was `saves`. */
function below(at: string[]): { path: string[]; saves: boolean } {
  let from = 0
  let saves = false
  while (from < at.length - 1 && HOLDER.test(at[from]!)) saves = at[from++]!.toLowerCase() === 'saves' || saves
  return { path: at.slice(from), saves }
}

function onOther(files: Seen[]): Found {
  const placed = files.map((file) => ({ file, ...below(file.at) }))
  /** The consoles that have a game of this name on the old card. */
  const games = new Map<string, Set<Dir>>()
  for (const { path } of placed) {
    const dir = path.length > 1 ? consoleOf(path[0]!) : undefined
    const [stem, ext] = split(last(path))
    if (dir && isGame(dir, ext)) games.set(stem, (games.get(stem) ?? new Set()).add(dir))
  }
  const taken = new Taken()
  const gamelists: Found['gamelists'] = []
  let left = 0
  for (const { file, path, saves } of placed) {
    const name = last(path)
    const folders = path.slice(0, -1)
    const data = folders.findIndex((folder) => folder.toLowerCase() === 'savedata')
    if (data > 0 && /^(psp|ppsspp)$/i.test(folders[data - 1]!)) {
      const id = folders[data + 1]
      // Beside the folders of the games, a file is of none.
      if (id) taken.add(file, `Saves/PSP/SAVEDATA/${path.slice(data + 1).join('/')}`, `PSP/SAVEDATA/${id}`, file.at.slice(0, file.at.length - path.length + data + 1).join('/'))
      continue
    }
    const dir = folders.length ? consoleOf(folders[0]!) : undefined
    if (dir && folders.length === 1 && name.toLowerCase() === 'gamelist.xml') {
      if (file.size > MAX_LIST) left++
      else if (file.size) gamelists.push({ from: file.from, dir })
      continue
    }
    if (/\.lpl$/i.test(name)) left++
    if (!SAVE.test(name) || !file.size) continue
    const [full, ext] = split(name)
    const maybe = folders.length ? (saves ? consolesOf(folders[0]!) : dir ? [dir] : []) : []
    // `Game.gba.sav` is the save of `Game.gba`.
    const [stem, kind] = split(full)
    const save = maybe.some((d) => kind && isGame(d, kind)) ? stem : full
    const sure = maybe.length > 1 ? maybe.filter((d) => games.get(save)?.has(d)) : maybe
    // The PSP has no save in one file.
    if (sure.length !== 1 || sure[0] === 'PSP' || (ext !== 'sav' && ext !== 'srm')) {
      left++
      continue
    }
    taken.add(file, `Saves/${sure[0]}/${save}.${ext}`, `${sure[0]}/${save}`, file.from)
  }
  const saves = taken.saves()
  return { kind: saves.length || gamelists.length ? 'other' : 'none', saves, lists: [], gamelists, left: left + taken.left }
}

/** What of an old card can be brought over, by the names of its files alone. */
export function find(files: CardFile[]): Found {
  const seen = rooted(files)
  const top = new Set(seen.filter(({ at }) => at.length > 1).map(({ at }) => at[0]!.toLowerCase()))
  return top.has('saves') && (top.has('games') || top.has('config')) ? onFloppy(seen) : onOther(seen)
}
