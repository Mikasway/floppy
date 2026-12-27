import { consoleOf } from '@/lib/library/folders'
import { readLibrary } from '@/lib/library/gamelist'
import { Media } from '@/lib/library/media'
import type { Offer } from '@/lib/library/match'

/** What a library may weigh. A list past these is left whole, and counted. */
const MAX_LIST = 16 * 1024 ** 2
const MAX_LISTS = 64
const MAX_GAMES = 20_000
const MAX_PICTURE = 16 * 1024 ** 2

export interface Library {
  offers: Offer[]
  /** Lists that were seen, and are not read. */
  leftLists: number
}

/** The games of the lists in a folder. Fails when one of its files can no longer be read. */
export async function readFolder(files: Map<string, File>): Promise<Library> {
  const media = new Media([...files.keys()])
  const offers: Offer[] = []
  let leftLists = 0
  let read = 0
  for (const [path, file] of files) {
    const at = path.split('/')
    const dir = at.length > 1 && at[at.length - 1]!.toLowerCase() === 'gamelist.xml' ? consoleOf(at[at.length - 2]!) : undefined
    if (!dir || !file.size) continue
    const games = file.size <= MAX_LIST && read < MAX_LISTS ? readLibrary(await file.text()) : null
    if (!games || offers.length + games.length > MAX_GAMES) {
      leftLists++
      continue
    }
    read++
    for (const game of games) offers.push({ dir, stem: game.stem, about: game.about, pictures: media.of(game, path, dir) })
  }
  return { offers, leftLists }
}

/** Whether these first bytes are those of a PNG, a JPEG or a WebP. */
export function isPicture(head: Uint8Array): boolean {
  const said = String.fromCharCode(...head)
  return said.startsWith('\u0089PNG\r\n\u001a\n') || said.startsWith('\u00ff\u00d8\u00ff') || /^RIFF[\s\S]{4}WEBP/.test(said)
}

/** The first of these files the page can draw, and whether there was one it cannot when none is. */
export async function pickPicture(pictures: Offer['pictures'], files: Map<string, File>): Promise<{ file?: File; logo: boolean; unread: boolean }> {
  for (const { path, logo } of pictures) {
    const file = files.get(path)!
    if (file.size > MAX_PICTURE) continue
    if (isPicture(new Uint8Array(await file.slice(0, 12).arrayBuffer()))) return { file, logo, unread: false }
  }
  return { logo: false, unread: pictures.length > 0 }
}
