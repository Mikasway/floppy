import { checkGame, gamePath, refusalOf, request, type GameRef } from '@/api/client'
import { failure, post, readable, UploadError } from '@/api/upload'

/** What the console takes. Said here before sending, not after a long upload for nothing. */
const MAX_ART = 8 * 1024 * 1024
const MAX_GUIDE = 4 * 1024 * 1024
const SAVES = ['.sav', '.srm']
const GUIDES = ['.txt']

const ASK_MS = 5000

/** A cut link says nothing of why: a console with no connection left also cuts, without reading the file. */
async function whyCut(): Promise<Error> {
  const late = new AbortController()
  const timer = setTimeout(() => late.abort(), ASK_MS)
  try {
    const { status } = await request('/api/tags', { signal: late.signal }, true)
    return new UploadError(status === 503 ? 'busy' : 'interrupted')
  } catch (e) {
    // A refused PIN can look like a cut link too: the login page then takes over.
    return e instanceof Error && refusalOf(e) ? e : new UploadError('cut')
  } finally {
    clearTimeout(timer)
  }
}

function ofType(file: File, types: string[]) {
  const name = file.name.toLowerCase()
  if (!types.some((type) => name.endsWith(type))) throw new UploadError('wrongType', types.join(' / '))
}

function upTo(file: File, max: number) {
  if (file.size > max) throw new UploadError('tooBig')
}

function reasonIn(body: string): string {
  try {
    return JSON.parse(body).error ?? ''
  } catch {
    return ''
  }
}

/** Sends a small file in one request. A cut link is reported, not resumed: it is sent again whole. */
async function sendWhole(game: GameRef, what: string, file: File): Promise<string> {
  // As bytes: Safari hangs on a file body.
  const bytes = await readable(file, 0, file.size)
  const path = gamePath(game, `/${what}`, { name: file.name })
  const { status, body } = await post(path, bytes.buffer, file.size).catch(async (e: unknown) => {
    throw refusalOf(e) ? e : await whyCut()
  })
  if (status === 200) return body
  checkGame(game, status, reasonIn(body))
  const e = failure(status, body)
  throw e instanceof UploadError ? e : new UploadError('busy')
}

export interface SaveUploadResult {
  ok: boolean
  resumeCores: string[]
}

export async function uploadGameSave(game: GameRef, file: File): Promise<SaveUploadResult> {
  ofType(file, SAVES)
  const data = JSON.parse(await sendWhole(game, 'saves', file))
  return { ok: data.ok === true, resumeCores: Array.isArray(data.resumeCores) ? data.resumeCores : [] }
}

export async function uploadGameGuide(game: GameRef, file: File): Promise<void> {
  ofType(file, GUIDES)
  upTo(file, MAX_GUIDE)
  await sendWhole(game, 'guides', file)
}

export async function uploadGameArt(game: GameRef, file: File): Promise<void> {
  upTo(file, MAX_ART)
  await sendWhole(game, 'art', file)
}
