import type { Found } from '@/lib/oldCard/find'
import { floppyLists, readGamelist } from '@/lib/oldCard/gamelist'
import { zip, type ZipEntry } from '@/lib/zip'

/** What the console takes of a list. One line more would have it refuse the whole bag. */
const CUT = /(favorites|finished|recents)\.txt$/
const MAX_LINES = 5000
const MAX_BYTES = 1024 ** 2

/** The first lines of a list. The bytes stay as they are: the console reads those of an old PC too. */
function firstLines(list: Uint8Array<ArrayBuffer>): Uint8Array<ArrayBuffer> {
  let lines = 0
  const end = list.findIndex((byte) => byte === 10 && ++lines === MAX_LINES)
  return end < 0 ? list : list.slice(0, end + 1)
}

/** Whether the console would read it as a list. A damaged one would have it refuse the whole bag. */
function readable(list: Uint8Array): boolean {
  if (list.length > MAX_BYTES) return false
  try {
    new TextDecoder('utf-8', { fatal: true }).decode(list)
    return true
  } catch {
    // Not in UTF-16, which starts so, and nothing no one can type.
    const wide = (list[0] === 0xff && list[1] === 0xfe) || (list[0] === 0xfe && list[1] === 0xff)
    // eslint-disable-next-line no-control-regex
    return !wide && !/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f-\u009f]/.test(new TextDecoder('windows-1252').decode(list))
  }
}

/**
 * Makes a moving bag of what was found on an old card. `read` gives the bytes of one of its files,
 * and fails when the card was taken out.
 */
export async function pack(found: Found, read: (path: string) => Promise<ArrayBuffer>): Promise<File> {
  let left = found.left
  const entries: ZipEntry[] = []
  const list = (name: string, data: Uint8Array<ArrayBuffer>) => {
    const lines = CUT.test(name) ? firstLines(data) : data
    if (!readable(lines)) left++
    else if (lines.length) entries.push({ name, data: lines })
  }
  for (const { from, to } of found.lists) list(to, new Uint8Array(await read(from)))
  const listed = []
  for (const { from, dir } of found.gamelists) {
    listed.push({ dir, games: readGamelist(new TextDecoder().decode(await read(from))) })
  }
  const { favorites, recents } = floppyLists(listed)
  if (favorites) list('Config/favorites.txt', new TextEncoder().encode(favorites))
  if (recents) list('Config/recents.txt', new TextEncoder().encode(recents))
  for (const { from, to } of found.saves) entries.push({ name: to, data: new Uint8Array(await read(from)) })
  const manifest = new TextEncoder().encode(JSON.stringify({ format: 1, skipped: left }))
  return new File([zip([{ name: 'floppy-bag.json', data: manifest }, ...entries])], 'floppy-old-card.zip', { type: 'application/zip' })
}
