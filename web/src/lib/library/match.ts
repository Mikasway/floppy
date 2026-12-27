import { bareTitle } from '@/lib/names'
import { shelvesOf } from '@/lib/library/folders'

/** A game of the library, with what it can bring. */
export interface Offer {
  dir: string
  stem: string
  about: string
  /** Files that may be its picture, the best first. */
  pictures: { path: string; logo: boolean }[]
}

/** A game of the console. */
export interface Mine {
  tag: string
  id: number
  rom: string
  name: string
  hasArt: boolean
  hasAbout: boolean
}

export interface Pair {
  offer: Offer
  game: Mine
}

export interface Matched {
  /** The same file name. */
  sure: Pair[]
  /** The same title under another file name, with no other game it could be. */
  twins: Pair[]
  /** The games of the library that are not on the console. */
  absent: number
}

/** The title alone: no region, accent or punctuation. */
const titleOf = (name: string) => bareTitle(name).normalize('NFKD').toLowerCase().replace(/[^\p{L}\p{N}]/gu, '')

/** The only one of each key, null where there are several. */
function alone<T>(all: T[], keys: (one: T) => string[]): Map<string, T | null> {
  const out = new Map<string, T | null>()
  for (const one of all) for (const key of keys(one)) out.set(key, out.has(key) ? null : one)
  return out
}

/** Two lists may tell of the same game: what one lacks, the other brings. */
function joined(offers: Offer[]): Offer[] {
  const out = new Map<string, Offer>()
  for (const offer of offers) {
    const key = `${offer.dir}/${offer.stem.toLowerCase()}`
    const first = out.get(key)
    out.set(key, first ? { ...first, about: first.about || offer.about, pictures: [...first.pictures, ...offer.pictures] } : offer)
  }
  return [...out.values()]
}

export function match(offers: Offer[], mine: Mine[]): Matched {
  const byName = new Map(mine.map((game) => [`${game.tag}/${game.name.toLowerCase()}`, game]))
  const taken = new Set<Mine>()
  const sure: Pair[] = []
  const others: Offer[] = []
  const all = joined(offers)
  for (const offer of all) {
    const game = shelvesOf(offer.dir).map((tag) => byName.get(`${tag}/${offer.stem.toLowerCase()}`)).find((g) => g && !taken.has(g))
    if (!game) others.push(offer)
    else {
      taken.add(game)
      sure.push({ offer, game })
    }
  }
  const title = (tag: string, name: string) => {
    const words = titleOf(name)
    return words ? [`${tag}/${words}`] : []
  }
  const left = alone(mine.filter((game) => !taken.has(game)), (game) => title(game.tag, game.name))
  const asked = alone(others, (offer) => shelvesOf(offer.dir).flatMap((tag) => title(tag, offer.stem)))
  const twins: Pair[] = []
  for (const offer of others) {
    const games = shelvesOf(offer.dir).flatMap((tag) => title(tag, offer.stem)).filter((key) => asked.get(key) === offer && left.has(key)).map((key) => left.get(key))
    if (games.length === 1 && games[0]) twins.push({ offer, game: games[0] })
  }
  return { sure, twins, absent: others.length - twins.length }
}
