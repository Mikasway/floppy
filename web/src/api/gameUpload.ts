import { checkSession, gameBase, refusalOf } from '@/api/client'
import { failure, post, readable, UploadError } from '@/api/upload'

/** What the console takes. Said here before sending, not after a long upload for nothing. */
const MAX_ART = 8 * 1024 * 1024
const MAX_GUIDE = 4 * 1024 * 1024
const SAVES = ['.sav', '.srm']
const GUIDES = ['.txt']

function ofType(file: File, types: string[]) {
  const name = file.name.toLowerCase()
  if (!types.some((type) => name.endsWith(type))) throw new UploadError('wrongType', types.join(' / '))
}

function upTo(file: File, max: number) {
  if (file.size > max) throw new UploadError('tooBig')
}

/** Sends a small file in one request. A cut link is reported, not resumed: it is sent again whole. */
async function sendWhole(tag: string, id: number, what: string, file: File): Promise<string> {
  // As bytes: Safari hangs on a file body.
  const bytes = await readable(file, 0, file.size)
  const path = `${gameBase(tag, id)}/${what}?name=${encodeURIComponent(file.name)}`
  const { status, body } = await post(path, bytes.buffer, file.size).catch((e: unknown) => {
    if (refusalOf(e)) throw e
    // A refused PIN can look like a cut link too: the login page then takes over.
    void checkSession()
    throw new UploadError('cut')
  })
  if (status === 200) return body
  const e = failure(status, body)
  throw e instanceof UploadError ? e : new UploadError('busy')
}

export interface SaveUploadResult {
  ok: boolean
  resumeCores: string[]
}

export async function uploadGameSave(tag: string, id: number, file: File): Promise<SaveUploadResult> {
  ofType(file, SAVES)
  const data = JSON.parse(await sendWhole(tag, id, 'saves', file))
  return { ok: data.ok === true, resumeCores: Array.isArray(data.resumeCores) ? data.resumeCores : [] }
}

export async function uploadGameGuide(tag: string, id: number, file: File): Promise<void> {
  ofType(file, GUIDES)
  upTo(file, MAX_GUIDE)
  await sendWhole(tag, id, 'guides', file)
}

export async function uploadGameArt(tag: string, id: number, file: File): Promise<void> {
  upTo(file, MAX_ART)
  await sendWhole(tag, id, 'art', file)
}
