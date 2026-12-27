import { match, type Mine, type Offer, type Pair } from '@/lib/library/match'
import { pickPicture } from '@/lib/library/read'

/** What one game is about to be given. */
export interface Gift {
  game: Mine
  /** The name it has in the library. */
  from: string
  picture?: File
  logo: boolean
  about: string
}

/** A game that keeps what it has, whatever the library has for it. */
export interface Kept {
  game: Mine
  picture: 'kept' | 'added' | 'none'
  about: 'kept' | 'added' | 'none'
}

export interface Plan {
  shelves: { tag: string; name: string; gifts: Gift[] }[]
  twins: Gift[]
  kept: Kept[]
  absent: number
  leftPictures: number
  leftLists: number
  /** The games of the library. */
  games: number
}

const byName = (a: { game: Mine }, b: { game: Mine }) => a.game.name.localeCompare(b.game.name)

/** What the library would bring to these games, each keeping what it has. `names` are those of the systems. */
export async function makePlan(offers: Offer[], mine: Mine[], names: Map<string, string>, files: Map<string, File>, leftLists: number): Promise<Plan> {
  const matched = match(offers, mine)
  const kept: Kept[] = []
  let leftPictures = 0
  const gift = async ({ offer, game }: Pair): Promise<{ gift: Gift; brings: boolean; had: boolean }> => {
    const { file, logo, unread } = game.hasArt ? { file: undefined, logo: false, unread: false } : await pickPicture(offer.pictures, files)
    if (unread) leftPictures++
    const about = game.hasAbout ? '' : offer.about
    const had = (game.hasArt && offer.pictures.length > 0) || (game.hasAbout && !!offer.about)
    return { gift: { game, from: offer.stem, picture: file, logo, about }, brings: !!file || !!about, had }
  }
  const shelves = new Map<string, Gift[]>([...names].map(([tag]) => [tag, []]))
  for (const pair of matched.sure) {
    const { gift: one, brings, had } = await gift(pair)
    const { game, offer } = pair
    if (brings) shelves.get(game.tag)?.push(one)
    if (had) {
      kept.push({
        game,
        picture: one.picture ? 'added' : game.hasArt && offer.pictures.length ? 'kept' : 'none',
        about: one.about ? 'added' : game.hasAbout && offer.about ? 'kept' : 'none',
      })
    }
  }
  const twins: Gift[] = []
  for (const pair of matched.twins) {
    const { gift: one, brings } = await gift(pair)
    if (brings) twins.push(one)
  }
  return {
    shelves: [...names].filter(([tag]) => shelves.get(tag)!.length).sort(([, a], [, b]) => a.localeCompare(b)).map(([tag, name]) => ({ tag, name, gifts: shelves.get(tag)!.sort(byName) })),
    twins: twins.sort(byName),
    kept: kept.sort(byName),
    absent: matched.absent, leftPictures, leftLists,
    games: matched.sure.length + matched.twins.length + matched.absent,
  }
}

export const picturesIn = (gifts: Gift[]) => gifts.filter((gift) => gift.picture).length
export const aboutsIn = (gifts: Gift[]) => gifts.filter((gift) => gift.about).length
