import { authHeaders, buildPath, listVolumes, request } from '@/api/client'

const RETRY_MS = 2000
const GIVE_UP_MS = 120_000
const STATUS_MS = 15_000
/** No byte leaves the browser for this long: the link is dead, even if nobody said so. */
const STALL_MS = 30_000
/** Everything is sent: the console still has to write it to the card. */
const WRITE_MS = 180_000

export type UploadFailure = 'space' | 'lost' | 'refused' | 'cancelled'

export class UploadError extends Error {
  readonly kind: UploadFailure
  readonly need: number
  readonly free: number
  constructor(kind: UploadFailure, message = '', need = 0, free = 0) {
    super(message)
    this.kind = kind
    this.need = need
    this.free = free
  }
}

/** The link or the console is busy: worth another try. */
class Interrupted extends Error {}

export interface UploadProgress {
  onProgress?: (pct: number) => void
  /** True while the page waits for the console to come back. */
  onWaiting?: (waiting: boolean) => void
}

/** Refuses a batch the card cannot take, before its first byte is sent. */
export async function ensureRoom(files: File[]): Promise<void> {
  const card = (await listVolumes())?.[0]
  if (!card?.totalBytes) return
  const need = files.reduce((sum, f) => sum + f.size, 0)
  if (need > card.freeBytes) throw new UploadError('space', '', need, card.freeBytes)
}

function failure(status: number, body: string): Error {
  if (status === 409 || status === 503) return new Interrupted()
  let message = ''
  try {
    message = JSON.parse(body).error ?? ''
  } catch {}
  return new UploadError(status === 507 ? 'space' : 'refused', message)
}

async function received(path: string, signal: AbortSignal): Promise<number> {
  const late = new AbortController()
  const stop = () => late.abort()
  const timer = setTimeout(stop, STATUS_MS)
  signal.addEventListener('abort', stop)
  try {
    const res = await request(path, { signal: late.signal }, true)
    const body = await res.text()
    if (!res.ok) throw failure(res.status, body)
    return JSON.parse(body).received
  } finally {
    clearTimeout(timer)
    signal.removeEventListener('abort', stop)
  }
}

function sendRest(path: string, file: File, from: number, signal: AbortSignal, onProgress?: (pct: number) => void): Promise<void> {
  return new Promise((resolve, reject) => {
    const xhr = new XMLHttpRequest()
    const stop = () => xhr.abort()
    let timer = setTimeout(stop, STALL_MS)
    const rest = file.slice(from)
    const settle = (end: () => void) => {
      clearTimeout(timer)
      signal.removeEventListener('abort', stop)
      end()
    }
    xhr.upload.addEventListener('progress', (e) => {
      clearTimeout(timer)
      timer = setTimeout(stop, e.loaded >= rest.size ? WRITE_MS : STALL_MS)
      if (file.size) onProgress?.(Math.floor(((from + Math.min(e.loaded, rest.size)) / file.size) * 100))
    })
    xhr.addEventListener('load', () => settle(() => (xhr.status === 200 ? resolve() : reject(failure(xhr.status, xhr.responseText)))))
    xhr.addEventListener('error', () => settle(() => reject(new Interrupted())))
    xhr.addEventListener('abort', () => settle(() => reject(new Interrupted())))
    xhr.open('POST', `${path}&offset=${from}`)
    for (const [name, value] of Object.entries(authHeaders())) xhr.setRequestHeader(name, value)
    signal.addEventListener('abort', stop)
    xhr.send(rest)
  })
}

function pause(signal: AbortSignal): Promise<void> {
  return new Promise((resolve) => {
    const timer = setTimeout(resolve, RETRY_MS)
    signal.addEventListener('abort', () => { clearTimeout(timer); resolve() }, { once: true })
  })
}

async function sendFile(path: string, file: File, signal: AbortSignal, { onProgress, onWaiting }: UploadProgress): Promise<void> {
  let best = -1
  let failingSince = 0
  for (;;) {
    try {
      const from = await received(path, signal)
      if (signal.aborted) throw new UploadError('cancelled')
      onWaiting?.(false)
      if (from > best) {
        best = from
        failingSince = 0
      }
      await sendRest(path, file, from, signal, onProgress)
      return
    } catch (e) {
      if (signal.aborted) throw new UploadError('cancelled')
      if (e instanceof UploadError || (e instanceof Error && e.message === 'Unauthorized')) throw e
      failingSince ||= Date.now()
      if (Date.now() - failingSince > GIVE_UP_MS) throw new UploadError('lost')
      onWaiting?.(true)
      await pause(signal)
    }
  }
}

/** Sends files one after the other. A cut link is picked up where the console stopped receiving. */
export function uploadFiles(
  resource: string,
  subpath: string[],
  files: File[],
  progress: UploadProgress = {},
): { promise: Promise<{ files: string[] }>; abort: () => void } {
  const stop = new AbortController()
  const run = async () => {
    for (const file of files) {
      const query = new URLSearchParams({ name: file.name, size: String(file.size), stamp: String(file.lastModified) })
      const path = `${buildPath(resource, ...subpath)}?upload&${query}`
      await sendFile(path, file, stop.signal, progress)
    }
    return { files: files.map((f) => f.name) }
  }
  return { promise: run(), abort: () => stop.abort() }
}
