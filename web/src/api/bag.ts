import { refusalOf, request, saveBlob } from '@/api/client'
import { ensureRoom, post, readable, UploadError } from '@/api/upload'

/** The biggest bag the console takes. */
export const MAX_BAG = 1024 ** 3
/** Past this, the console hangs up on a bag it refuses: the page would never read why. */
const READ_ON = 64 * 1024 ** 2
/** Everything is sent: the console still reads the whole bag, and the saves of the card. */
const CHECK_MS = 900_000

export interface BagGame {
  name: string
  platform: string
  /** Whether the page of the game gives the old save back. */
  restorable: boolean
}

export type BagList = 'favorites' | 'finished' | 'recents'

/** What a bag changes on the card. A game counts once, however many files its save is. */
export interface BagChanges {
  saves_new: number
  saves_same: number
  saves_replaced: BagGame[]
  /** Games with another save here, that stays as the user asked. A console from before does not say. */
  saves_kept?: BagGame[]
  /** Saves that come without their game being on the card. A console from before does not say. */
  saves_without_game?: number
  lists_added: Record<BagList, number>
  /** Games of the bag that a full list has no room for. */
  lists_left: Record<BagList, number>
  /** Whether the play time or the last date of a game changes. A console from before does not say. */
  played?: boolean
  /** Games that get their status from the bag. A console from before does not say. */
  statuses_added?: number
  collections_new?: number
  collections_merged?: number
  collection_games_added?: number
  collections_left?: number
  settings_replaced: number
  /** Files of the bag this console does not know. */
  ignored: number
  /** Lists of hidden games left out: the kid mode of the card keeps its own. */
  hidden_kept: number
}

export interface BagPreview extends BagChanges {
  /** Tells this bag from another one sent meanwhile. */
  id: string
  /** Files the card it was made on could not put in it. */
  skipped: number
  /** Whether there is room for the saves that take the place of the card's too. A console from before does not say. */
  room_for_all?: boolean
}

/** Where a bag stopped, what came before being on the card. */
export interface BagStop {
  files: number
  at: BagGame | null
  mixed: boolean
  resume_aside: boolean
}

/** Why the console, or the page before it, said no. `code` is what the words are chosen by. */
export class BagError extends Error {
  readonly code: string
  readonly path: string
  readonly need: number
  readonly free: number
  readonly stopped: BagStop | null
  constructor(code: string, more: { path?: string; need?: number; free?: number; stopped?: BagStop } = {}) {
    super(code)
    this.code = code
    this.path = more.path ?? ''
    this.need = more.need ?? 0
    this.free = more.free ?? 0
    this.stopped = more.stopped ?? null
  }
}

function refused(body: string): BagError {
  let said: Record<string, any> = {}
  try {
    said = JSON.parse(body) ?? {}
  } catch {
    // No reason the page can read.
  }
  const { path, need, free } = said
  if (said.code !== 'stopped') return new BagError(String(said.code ?? ''), { path, need, free })
  const { files, at, mixed, resume_aside } = said
  return new BagError(String(said.reason ?? ''), { path, need, free, stopped: { files, at, mixed, resume_aside } })
}

/** A cut link has one name here. A refused PIN keeps its own: the page is leaving for the login. */
function lost(e: unknown): never {
  throw e instanceof BagError || refusalOf(e) ? e : new BagError('lost')
}

async function ask(path: string, init?: RequestInit): Promise<Response> {
  const res = await request(path, init, true).catch(lost)
  if (!res.ok) throw refused(await res.text().catch(lost))
  return res
}

/** Has the console pack a bag, and saves it on this computer. `skipped` files of the card are not in it. */
export async function downloadBag(): Promise<{ name: string; skipped: number }> {
  const res = await ask('/api/bag')
  const name = /filename="([^"]+)"/.exec(res.headers.get('Content-Disposition') ?? '')?.[1] ?? 'floppy-bag.zip'
  saveBlob(await res.blob().catch(lost), name)
  return { name, skipped: Number(res.headers.get('X-Floppy-Skipped')) || 0 }
}

/** What the console would say at once of any bag, asked with an empty one before a long send. */
async function ensureWelcome(file: File, signal?: AbortSignal) {
  try {
    await ensureRoom([file])
  } catch (e) {
    if (e instanceof UploadError) throw new BagError('no_room', { need: e.need, free: e.free })
    throw e
  }
  try {
    await ask('/api/bag', { method: 'POST', body: '', signal })
  } catch (e) {
    if (!(e instanceof BagError) || e.code !== 'not_a_bag') throw e
  }
}

/**
 * Sends a bag, and brings back what it would change. Nothing is written on the card yet. With `keep`,
 * room is only asked for what the card lacks.
 */
export async function sendBag(file: File, onProgress?: (pct: number) => void, signal?: AbortSignal, keep = false): Promise<BagPreview> {
  if (file.size > MAX_BAG) throw new BagError('too_big')
  if (file.size > READ_ON) await ensureWelcome(file, signal)
  let answer: { status: number; body: string }
  try {
    answer = await post(keep ? '/api/bag?keep' : '/api/bag', file, file.size, signal, (sent) => {
      if (file.size) onProgress?.(Math.floor((sent / file.size) * 100))
    }, CHECK_MS)
  } catch (e) {
    // A file gone from this computer looks like a cut link too.
    if (!refusalOf(e)) await readable(file, 0, 1)
    return lost(e)
  }
  if (answer.status !== 200) throw refused(answer.body)
  return JSON.parse(answer.body)
}

/** Unpacks the bag that waits on the console, when it is still that one. With `keep`, the card keeps its own saves. */
export async function applyBag(id: string, keep = false): Promise<BagChanges> {
  const res = await ask(`/api/bag?apply=${encodeURIComponent(id)}${keep ? '&keep' : ''}`, { method: 'POST' })
  return res.json().catch(lost)
}

/** Throws the waiting bag away, when it is still that one. The console does it too when it closes the page. */
export async function dropBag(id: string): Promise<void> {
  await ask(`/api/bag?id=${encodeURIComponent(id)}`, { method: 'DELETE' }).catch(() => {})
}
