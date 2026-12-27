import { askGame, gamePath, request, type GameRef, type PlatformGames } from '@/api/client'
import { accepted, ConsoleRefusal } from '@/api/refusal'
import { post } from '@/api/upload'

/** The games of a system, null when this console does not know it. */
export async function libraryGames(tag: string): Promise<PlatformGames | null> {
  const res = await request(`/api/games/${encodeURIComponent(tag)}`, undefined, true)
  if (res.status === 404) return null
  return (await accepted(res)).json()
}

/**
 * What became of something sent for a game that had none:
 * - `kept`: it has one by now, which stays;
 * - `moved`: another game is at its place in the list;
 * - `unread`: the console cannot take this one;
 * - `room`, `card`: the card is full, or failed;
 * - `again`: nothing sure came back, or the console is busy.
 */
export type Sent = 'added' | 'kept' | 'moved' | 'unread' | 'room' | 'card' | 'again'

function outcome(status: number, body: string): Sent {
  if (status === 200) return 'added'
  if (status === 409) {
    if (body.includes('a file with that name exists')) return 'kept'
    return body.includes('the game at that id has changed') ? 'moved' : 'again'
  }
  if (status === 503) return 'again'
  if (status === 507) return 'room'
  if (status === 404) return 'moved'
  return status === 400 || status === 413 ? 'unread' : 'card'
}

/** Never waits for ever: a link where nothing moves any more is cut. A refused PIN is thrown. */
async function send(game: GameRef, what: string, query: Record<string, string>, data: Blob): Promise<Sent> {
  // As bytes: Safari hangs on a file body.
  const bytes = await data.arrayBuffer()
  const answer = await post(gamePath(game, `/${what}`, { new: '', ...query }), bytes, bytes.byteLength).catch((e: unknown) => {
    if (e instanceof Error && e.message === 'Interrupted') return null
    throw e
  })
  return answer ? outcome(answer.status, answer.body) : 'again'
}

/** A first picture: a logo on a plain ground, or anything else whole, never cut. */
export const sendPicture = (game: GameRef, png: Blob, logo: boolean) => send(game, 'art', logo ? { logo: '' } : { whole: '' }, png)

export const sendAbout = (game: GameRef, text: string) => send(game, 'about', {}, new Blob([text]))

/** What a game is about, empty when nothing says so. */
export async function readAbout(game: GameRef): Promise<string> {
  try {
    return (await (await askGame(game, '/about')).json()).text
  } catch (e) {
    if (e instanceof ConsoleRefusal && e.status === 404) return ''
    throw e
  }
}

export async function deleteAbout(game: GameRef): Promise<void> {
  await askGame(game, '/about', {}, { method: 'DELETE' })
}
