import { authHeaders, buildPath, checkPin, listVolumes, refusalOf, request } from '@/api/client'

const RETRY_MS = 2000
const GIVE_UP_MS = 120_000
/** Sends in a row that brought nothing more to the console. */
const MAX_BARREN = 10
const SAMPLE = 64 * 1024
const STATUS_MS = 15_000
/** No byte leaves the browser for this long: the link is dead, even if nobody said so. */
const STALL_MS = 30_000
/** Everything is sent: the console still has to write it to the card. */
const WRITE_MS = 180_000

export type UploadFailure = 'space' | 'tooBig' | 'wrongType' | 'lost' | 'cut' | 'interrupted' | 'busy' | 'unreadable' | 'refused' | 'cancelled'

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

/** Worth another try: the link was cut, or the console is busy. */
class Interrupted extends Error {
  readonly busy: boolean
  constructor(busy = false) {
    super('Interrupted')
    this.busy = busy
  }
}

export interface UploadProgress {
  onProgress?: (pct: number) => void
  /** True while the page waits for the console to come back. */
  onWaiting?: (waiting: boolean) => void
}

/** Refuses a batch the card cannot take, before its first byte is sent. */
export async function ensureRoom(files: File[]): Promise<void> {
  // Unknown room refuses nothing: the console checks each file again.
  const card = (await listVolumes(true).catch(() => []))[0]
  if (!card?.totalBytes) return
  const need = files.reduce((sum, f) => sum + f.size, 0)
  if (need > card.freeBytes) throw new UploadError('space', '', need, card.freeBytes)
}

export function failure(status: number, body: string): Error {
  if (status === 409 || status === 503) return new Interrupted(true)
  let message = ''
  try {
    message = JSON.parse(body).error ?? ''
  } catch {}
  if (status === 507) return new UploadError('space')
  if (status === 413) return new UploadError('tooBig')
  return new UploadError('refused', message)
}

async function received(path: string, signal: AbortSignal): Promise<{ from: number; done: boolean }> {
  const late = new AbortController()
  const stop = () => late.abort()
  const timer = setTimeout(stop, STATUS_MS)
  signal.addEventListener('abort', stop)
  try {
    const res = await request(path, { signal: late.signal }, true)
    const body = await res.text()
    if (!res.ok) throw failure(res.status, body)
    const { received: from, done } = JSON.parse(body)
    return { from, done: done === true }
  } finally {
    clearTimeout(timer)
    signal.removeEventListener('abort', stop)
  }
}

/** Sends a body of `size` bytes. Slow is fine: only a link where nothing moves any more is cut. */
export function post(
  url: string,
  data: Blob | ArrayBuffer,
  size: number,
  signal?: AbortSignal,
  onSent?: (bytes: number) => void,
  writeMs = WRITE_MS,
): Promise<{ status: number; body: string }> {
  // An abort already past is not told again to who listens from here on.
  if (signal?.aborted) return Promise.reject(new Interrupted())
  return new Promise((resolve, reject) => {
    const xhr = new XMLHttpRequest()
    const stop = () => xhr.abort()
    let timer = setTimeout(stop, STALL_MS)
    const settle = (end: () => void) => {
      clearTimeout(timer)
      signal?.removeEventListener('abort', stop)
      end()
    }
    xhr.upload.addEventListener('progress', (e) => {
      clearTimeout(timer)
      timer = setTimeout(stop, e.loaded >= size ? writeMs : STALL_MS)
      onSent?.(Math.min(e.loaded, size))
    })
    xhr.addEventListener('load', () => settle(() => {
      try {
        checkPin(xhr.status)
        resolve({ status: xhr.status, body: xhr.responseText })
      } catch (e) {
        reject(e)
      }
    }))
    xhr.addEventListener('error', () => settle(() => reject(new Interrupted())))
    xhr.addEventListener('abort', () => settle(() => reject(new Interrupted())))
    xhr.open('POST', url)
    for (const [name, value] of Object.entries(authHeaders())) xhr.setRequestHeader(name, value)
    signal?.addEventListener('abort', stop)
    xhr.send(data)
  })
}

async function sendRest(path: string, file: File, from: number, signal: AbortSignal, onProgress?: (pct: number) => void): Promise<void> {
  const rest = file.slice(from)
  const { status, body } = await post(`${path}&offset=${from}`, rest, rest.size, signal, (sent) => {
    if (file.size) onProgress?.(Math.floor(((from + sent) / file.size) * 100))
  })
  if (status !== 200) throw failure(status, body)
}

function pause(signal: AbortSignal): Promise<void> {
  return new Promise((resolve) => {
    const timer = setTimeout(resolve, RETRY_MS)
    signal.addEventListener('abort', () => { clearTimeout(timer); resolve() }, { once: true })
  })
}

export async function readable(file: File, from: number, length: number): Promise<Uint8Array<ArrayBuffer>> {
  try {
    return new Uint8Array(await file.slice(from, from + length).arrayBuffer())
  } catch {
    throw new UploadError('unreadable', file.name)
  }
}

/** Tells apart files of the same name, size and date by their start, middle and end. */
async function digest(file: File): Promise<string> {
  let hash = 0x811c9dc5
  for (const from of [0, Math.floor(file.size / 2), Math.max(0, file.size - SAMPLE)]) {
    for (const byte of await readable(file, from, SAMPLE)) hash = Math.imul(hash ^ byte, 0x01000193)
  }
  return (hash >>> 0).toString(16)
}

async function sendFile(path: string, file: File, signal: AbortSignal, { onProgress, onWaiting }: UploadProgress): Promise<void> {
  let best = -1
  let barren = 0
  let silentSince = 0
  let retry = ''
  for (;;) {
    try {
      const { from, done } = await received(path + retry, signal)
      if (signal.aborted) throw new UploadError('cancelled')
      onWaiting?.(false)
      if (done) return
      silentSince = 0
      barren = from > best ? 0 : barren + 1
      best = from
      if (barren > MAX_BARREN) throw new UploadError('lost')
      retry = '&retry'
      await sendRest(path, file, from, signal, onProgress)
      return
    } catch (e) {
      if (signal.aborted) throw new UploadError('cancelled')
      if (e instanceof UploadError || refusalOf(e)) throw e
      // A file gone from this computer looks like a cut link too.
      await readable(file, Math.max(0, best), 1)
      silentSince ||= Date.now()
      if (Date.now() - silentSince > GIVE_UP_MS) {
        throw new UploadError(e instanceof Interrupted && e.busy ? 'busy' : 'lost')
      }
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
      const stamp = `${file.lastModified}-${await digest(file)}`
      const query = new URLSearchParams({ name: file.name, size: String(file.size), stamp })
      const path = `${buildPath(resource, ...subpath)}?upload&${query}`
      await sendFile(path, file, stop.signal, progress)
    }
    return { files: files.map((f) => f.name) }
  }
  return { promise: run(), abort: () => stop.abort() }
}
