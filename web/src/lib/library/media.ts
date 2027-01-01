import { TAKES_LOGO, consoleOf } from '@/lib/library/folders'
import type { LibraryGame, PictureKind } from '@/lib/library/gamelist'

/** Folders some systems keep their pictures in, without a word of them in the list. */
const KEPT_IN: Record<PictureKind, string[]> = {
  logo: ['marquees'], box: ['covers'], title: ['titlescreens'], image: ['miximages', 'screenshots'],
}
const PICTURE = /\.(png|jpe?g|webp|gif|svg|bmp)$/i
const bare = (name: string) => name.replace(/(?<=.)\.[^.]*$/, '')

/**
 * The pictures among the files that were chosen. What a list says of one is only a name to look
 * for: it opens nothing, and one that leads out of the folder is found nowhere.
 */
export class Media {
  private readonly byName = new Map<string, { path: string; at: string[] }[]>()
  /** By system, kind of folder and game. */
  private readonly kept = new Map<string, string>()

  constructor(paths: string[]) {
    for (const path of paths) {
      if (!PICTURE.test(path)) continue
      const at = path.toLowerCase().split('/')
      const name = at[at.length - 1]!
      const same = this.byName.get(name)
      if (same) same.push({ path, at })
      else this.byName.set(name, [{ path, at }])
      const media = at.lastIndexOf('downloaded_media')
      if (media >= 0 && at.length > media + 3) {
        const key = [consoleOf(at[media + 1]!), at[media + 2], bare(at.slice(media + 3).join('/'))].join('/')
        if (!this.kept.has(key)) this.kept.set(key, path)
      }
    }
  }

  /** The file `said` by the list at `list`: the one that ends most like it, and is of the same system. */
  private find(said: string, list: string, dir: string): string | undefined {
    const home = list.toLowerCase().split('/').slice(0, -1)
    const relative = !/^([/~]|[a-z]:)/i.test(said)
    const parts = said.toLowerCase().split('/').filter((part) => part && part !== '.' && part !== '~')
    if (parts.includes('..')) return undefined
    const want = relative ? [...home.slice(-1), ...parts] : parts
    let best = 0
    let found: string | undefined
    for (const { path, at } of this.byName.get(want[want.length - 1] ?? '') ?? []) {
      let same = 0
      while (same < want.length && same < at.length && want[want.length - 1 - same] === at[at.length - 1 - same]) same++
      // A picture of the same name may be of another system: the folder of this one is in what they share.
      if (!want.slice(want.length - same, -1).some((part) => consoleOf(part) === dir)) continue
      // Beside its list, no other can be meant.
      const beside = relative && at.length === home.length + parts.length && home.every((part, i) => part === at[i])
      const score = beside ? Infinity : same
      if (score > best) [best, found] = [score, path]
      else if (score === best) found = undefined
    }
    return found
  }

  /** The files that may be the picture of a game, the best first: a logo where the label is made for one. */
  of(game: LibraryGame, list: string, dir: string): { path: string; logo: boolean }[] {
    const kinds: PictureKind[] = TAKES_LOGO.includes(dir) ? ['logo', 'box', 'image'] : dir === 'PSP' ? ['title', 'image'] : ['box', 'image']
    const name = bare(game.path.replace(/^\.\//, '')).toLowerCase()
    return kinds.flatMap((kind) => {
      const said = game.pictures[kind].map((path) => this.find(path, list, dir))
      const kept = KEPT_IN[kind].map((folder) => this.kept.get([dir, folder, name].join('/')))
      return [...new Set([...said, ...kept])].filter((path) => path !== undefined).map((path) => ({ path, logo: kind === 'logo' }))
    })
  }
}
