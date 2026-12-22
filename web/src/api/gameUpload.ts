import { checkSession, gameBase, refusalOf, request } from '@/api/client'
import { failure, readable, UploadError, WRITE_MS } from '@/api/upload'

/** What the console takes for a label. Past it, it closes the link before the page can read why. */
const MAX_ART = 8 * 1024 * 1024

/** Sends a small file in one request. A cut link is reported, not resumed: it is sent again whole. */
async function sendWhole(path: string, file: File): Promise<string> {
  // As bytes: Safari hangs on a file body.
  const bytes = await readable(file, 0, file.size)
  const late = new AbortController()
  const timer = setTimeout(() => late.abort(), WRITE_MS)
  let status: number
  let body: string
  try {
    const res = await request(path, { method: 'POST', body: bytes.buffer, signal: late.signal }, true)
    status = res.status
    body = await res.text()
  } catch (e) {
    if (refusalOf(e)) throw e
    // A refused PIN can look like a cut link too: the login page then takes over.
    void checkSession()
    throw new UploadError('cut')
  } finally {
    clearTimeout(timer)
  }
  if (status === 200) return body
  const e = failure(status, body)
  throw e instanceof UploadError ? e : new UploadError('busy')
}

function sendTo(tag: string, id: number, what: string, file: File): Promise<string> {
  return sendWhole(`${gameBase(tag, id)}/${what}?name=${encodeURIComponent(file.name)}`, file)
}

export interface SaveUploadResult {
  ok: boolean
  resumeCores: string[]
}

export async function uploadGameSave(tag: string, id: number, file: File): Promise<SaveUploadResult> {
  const data = JSON.parse(await sendTo(tag, id, 'saves', file))
  return { ok: data.ok === true, resumeCores: Array.isArray(data.resumeCores) ? data.resumeCores : [] }
}

export async function uploadGameGuide(tag: string, id: number, file: File): Promise<void> {
  await sendTo(tag, id, 'guides', file)
}

export async function uploadGameArt(tag: string, id: number, file: File): Promise<void> {
  if (file.size > MAX_ART) throw new UploadError('tooBig')
  await sendTo(tag, id, 'art', file)
}
