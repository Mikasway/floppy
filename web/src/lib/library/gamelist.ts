import { value } from '@/lib/oldCard/gamelist'

/** The pictures a list tells of, by what they show. */
export const PICTURES = { logo: ['marquee', 'wheel'], box: ['boxart', 'thumbnail'], title: ['titleshot'], image: ['image'] } as const
export type PictureKind = keyof typeof PICTURES

export interface LibraryGame {
  /** As the list has it: only ever compared with the names of the files that were chosen. */
  path: string
  /** The name of its file without the extension, by which Floppy knows a game. */
  stem: string
  about: string
  pictures: Record<PictureKind, string[]>
}

const MAX_PATH = 1024
/** What the console takes of a description. */
const MAX_ABOUT = 8 * 1024

/** The text without its parts from `from` to `to`. In one pass, whatever the text. */
function without(text: string, from: string, to: string): string {
  let out = ''
  let at = 0
  for (;;) {
    const start = text.indexOf(from, at)
    const end = start < 0 ? -1 : text.indexOf(to, start + from.length)
    if (end < 0) return out + text.slice(at)
    out += text.slice(at, start)
    at = end + to.length
  }
}

/** The text without what cannot be seen, cut to what the console takes. */
export function cleanAbout(text: string): string {
  // eslint-disable-next-line no-control-regex
  const seen = text.replace(/\r\n?/g, '\n').replace(/[\u0000-\u0008\u000b-\u001f\u007f-\u009f\ufeff]/g, '').trim()
  const bytes = new TextEncoder().encode(seen)
  if (bytes.length <= MAX_ABOUT) return seen
  // Never in the middle of a letter.
  let end = MAX_ABOUT
  while ((bytes[end]! & 0xc0) === 0x80) end--
  return new TextDecoder().decode(bytes.subarray(0, end)).trim()
}

/**
 * The games of a `gamelist.xml`, those written whole when it was cut. Null for one that declares
 * entities of its own, which no such list needs.
 */
export function readLibrary(xml: string): LibraryGame[] | null {
  if (/<!(DOCTYPE|ENTITY)/i.test(xml)) return null
  const text = without(xml, '<!--', '-->')
  const games: LibraryGame[] = []
  let at = 0
  for (;;) {
    const end = text.indexOf('</game>', at)
    if (end < 0) return games
    const part = text.slice(at, end)
    at = end + 7
    const start = Math.max(...[...'> \t\r\n'].map((after) => part.lastIndexOf(`<game${after}`)))
    if (start < 0) continue
    const game = part.slice(start)
    const read = (tag: string) => {
      const said = value(game, tag)
      return said.length <= MAX_PATH ? said : ''
    }
    const path = read('path').replace(/\\/g, '/')
    const stem = path.slice(path.lastIndexOf('/') + 1).replace(/(?<=.)\.[^.]*$/, '')
    // eslint-disable-next-line no-control-regex
    if (!stem || /[\u0000-\u001f]/.test(stem)) continue
    const of = (kind: PictureKind) => PICTURES[kind].map(read).filter(Boolean).map((p) => p.replace(/\\/g, '/'))
    games.push({
      path, stem,
      about: cleanAbout(value(game, 'desc')),
      pictures: { logo: of('logo'), box: of('box'), title: of('title'), image: of('image') },
    })
  }
}
