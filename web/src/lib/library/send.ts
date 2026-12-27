import type { GameRef } from '@/api/client'
import { libraryGames, sendAbout, sendPicture, type Sent } from '@/api/library'
import type { Gift } from '@/lib/library/plan'
import { shrunk } from '@/lib/shrink'

/** The console draws a label far smaller than this. */
const MAX_SIDE = 1024
const TRIES = 3
const PAUSE_MS = 2000

/** Why the import ended before its last game. */
export type Halt = 'lost' | 'room' | 'card' | 'gone'

export interface Tally {
  /** Games gone through, whatever each has kept. */
  games: number
  pictures: number
  abouts: number
  /** Pictures and descriptions the console got from elsewhere since the preview. */
  keptPictures: number
  keptAbouts: number
  /** What the page or the console could not read. */
  unread: number
  /** Games that are no longer on the console. */
  missing: number
}

export const emptyTally = (): Tally => ({ games: 0, pictures: 0, abouts: 0, keptPictures: 0, keptAbouts: 0, unread: 0, missing: 0 })

/** Where a game is now in the list of the console, null when it is no longer there. */
async function placeOf(game: GameRef): Promise<GameRef | null> {
  const list = await libraryGames(game.tag)
  const now = list?.games.find(({ rom }) => rom === game.rom)
  return now ? { ...game, id: now.id } : null
}

/** Sends once more what may not have arrived. What the console then has is ours: nothing was there before. */
async function insist(game: GameRef, send: (game: GameRef) => Promise<Sent>, stopped: () => boolean): Promise<{ sent: Sent; at: GameRef }> {
  let at = game
  let doubt = false
  let moved = false
  for (let tries = 1; ; tries++) {
    const sent = await send(at)
    if (sent === 'moved' && !moved) {
      moved = true
      const now = await placeOf(at)
      if (!now) return { sent, at }
      at = now
    } else if (sent !== 'again') {
      return { sent: sent === 'kept' && doubt ? 'added' : sent, at }
    } else {
      doubt = true
      if (tries >= TRIES || stopped()) return { sent, at }
      await new Promise((resolve) => setTimeout(resolve, PAUSE_MS))
    }
  }
}

/** The PNG for the console, `unread` for what is no picture, `gone` when its file can no longer be read. */
async function drawn(file: File): Promise<Blob | 'unread' | 'gone'> {
  try {
    return await shrunk(file, MAX_SIDE)
  } catch {
    return file.slice(0, 1).arrayBuffer().then(() => 'unread' as const, () => 'gone' as const)
  }
}

/**
 * Gives each game what it lacks, one after the other. `tally` is kept up to date on the way.
 * Tells why it ended early, or null. A refused PIN is thrown.
 */
export async function sendGifts(gifts: Gift[], tally: Tally, stopped: () => boolean): Promise<Halt | null> {
  const halts = { room: 'room', card: 'card', again: 'lost' } as const
  for (const { game, picture, logo, about } of gifts) {
    if (stopped()) return null
    let at: GameRef = { tag: game.tag, id: game.id, rom: game.rom }
    let missing = false
    if (picture) {
      const png = await drawn(picture)
      if (png === 'gone') return 'gone'
      if (png === 'unread') tally.unread++
      else {
        const { sent, at: now } = await insist(at, (ref) => sendPicture(ref, png, logo), stopped)
        at = now
        if (sent === 'room' || sent === 'card' || sent === 'again') return halts[sent]
        if (sent === 'added') tally.pictures++
        else if (sent === 'kept') tally.keptPictures++
        else if (sent === 'unread') tally.unread++
        else missing = true
      }
    }
    if (about && !missing) {
      const { sent } = await insist(at, (ref) => sendAbout(ref, about), stopped)
      if (sent === 'room' || sent === 'card' || sent === 'again') return halts[sent]
      if (sent === 'added') tally.abouts++
      else if (sent === 'kept') tally.keptAbouts++
      else if (sent === 'unread') tally.unread++
      else missing = true
    }
    if (missing) tally.missing++
    tally.games++
  }
  return null
}
