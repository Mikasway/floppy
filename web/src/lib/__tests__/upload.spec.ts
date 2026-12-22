import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { ensureRoom, uploadFiles, UploadError } from '@/api/upload'
import { listVolumes, refusalOf, setConnectionErrorHandler } from '@/api/client'
import { useFreeSpace } from '@/composables/useFreeSpace'
import { i18n } from '@/i18n'
import { uploadErrorText } from '@/lib/uploadError'

// This computer may speak French: the texts checked here are the English ones.
i18n.global.locale.value = 'en'

/** The console: keeps what it received, and cuts the link after `cuts[n]` bytes of the nth send. */
class Console {
  data = ''
  sends: { from: number; url: string }[] = []
  cuts: number[] = []
  reply: Response | null = null
  free = 1000
  /** Answers given once everything is sent, instead of a success. */
  answers: number[] = []
  /** What the console says of the last send when asked again. */
  ended: Response | null = null
  asked: string[] = []

  fetch = async (url: string) => {
    if (url === '/api/fs') {
      return Response.json({ volumes: [{ id: 'card', totalBytes: 5000, freeBytes: this.free }] })
    }
    this.asked.push(url)
    if (url.includes('&retry') && this.ended) return this.ended
    return this.reply ?? Response.json({ received: this.data.length })
  }
}

let device: Console

class FakeXhr extends EventTarget {
  upload = new EventTarget()
  status = 0
  responseText = '{}'
  url = ''
  open(_method: string, url: string) { this.url = url }
  setRequestHeader() {}
  abort() { this.dispatchEvent(new Event('abort')) }
  async send(body: Blob) {
    const text = await body.text()
    const cut = device.cuts.shift()
    const answer = device.answers.shift()
    device.sends.push({ from: Number(new URL(this.url, 'http://x').searchParams.get('offset')), url: this.url })
    if (cut === -1) return
    device.data += cut === undefined ? text : text.slice(0, cut)
    this.upload.dispatchEvent(Object.assign(new Event('progress'), { loaded: cut ?? text.length }))
    if (answer !== undefined) {
      this.status = answer
      this.dispatchEvent(new Event('load'))
      return
    }
    if (cut === undefined) this.status = 200
    this.dispatchEvent(new Event(cut === undefined ? 'load' : 'error'))
  }
}

const file = new File(['0123456789'], 'Émeraude & co.gba', { lastModified: 7 })

beforeEach(() => {
  vi.useFakeTimers()
  device = new Console()
  vi.stubGlobal('fetch', vi.fn((url: string) => device.fetch(url)))
  vi.stubGlobal('XMLHttpRequest', FakeXhr)
})
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

async function outcome<T>(promise: Promise<T>, ms = 200_000): Promise<T | UploadError> {
  const settled = promise.catch((e: UploadError) => e)
  await vi.advanceTimersByTimeAsync(ms)
  return settled
}

describe('uploads', () => {
  it('sends a file whole, with its size and date', async () => {
    const seen: number[] = []
    const sent = await outcome(uploadFiles('roms', ['GBA'], [file], { onProgress: (p) => seen.push(p) }).promise)
    expect(sent).toEqual({ files: [file.name] })
    const url = new URL(device.sends[0]!.url, 'http://x')
    expect(url.pathname).toBe('/api/roms/GBA')
    expect(url.searchParams.get('name')).toBe(file.name)
    expect(url.searchParams.get('size')).toBe('10')
    expect(url.searchParams.get('stamp')).toMatch(/^7-[0-9a-f]+$/)
    expect(seen).toEqual([100])
  })

  it('goes on where the console stopped receiving', async () => {
    device.cuts = [4, 3]
    const waits: boolean[] = []
    const seen: number[] = []
    await outcome(uploadFiles('roms', ['GBA'], [file], { onWaiting: (w) => waits.push(w), onProgress: (p) => seen.push(p) }).promise)
    expect(device.sends.map((s) => s.from)).toEqual([0, 4, 7])
    expect(device.data).toBe('0123456789')
    expect(waits).toEqual([false, true, false, true, false])
    expect(seen).toEqual([40, 70, 100])
  })

  it('notices a link that died in silence', async () => {
    device.cuts = [-1]
    await outcome(uploadFiles('roms', ['GBA'], [file]).promise)
    expect(device.sends).toHaveLength(2)
    expect(device.data).toBe('0123456789')
  })

  it('gives up once the console stays away, and says so', async () => {
    vi.stubGlobal('fetch', vi.fn().mockRejectedValue(new TypeError('offline')))
    const e = (await outcome(uploadFiles('roms', ['GBA'], [file]).promise)) as UploadError
    expect(e.kind).toBe('lost')
    expect(uploadErrorText(e, 'Failed')).toContain('send the file again to resume')
  })

  it('stops at a refusal and shows its reason', async () => {
    device.reply = Response.json({ error: 'forbidden' }, { status: 400 })
    const e = (await outcome(uploadFiles('roms', ['GBA'], [file]).promise)) as UploadError
    expect(e.kind).toBe('refused')
    expect(uploadErrorText(e, 'Failed')).toBe('Failed: forbidden')
    expect(device.sends).toHaveLength(0)
  })

  it('goes on when the console answers that the upload was cut', async () => {
    device.cuts = [4]
    device.answers = [409]
    expect(await outcome(uploadFiles('roms', ['GBA'], [file]).promise)).toEqual({ files: [file.name] })
    expect(device.sends.map((s) => s.from)).toEqual([0, 4])
  })

  it('shows a write failure whose answer was lost, without sending again', async () => {
    device.cuts = [4]
    device.ended = Response.json({ error: 'the card is read-only' }, { status: 500 })
    const e = (await outcome(uploadFiles('roms', ['GBA'], [file]).promise)) as UploadError
    expect(uploadErrorText(e, 'Failed')).toBe('Failed: the card is read-only')
    expect(device.sends).toHaveLength(1)
  })

  it('does not send again a file whose success was lost', async () => {
    device.cuts = [10]
    device.ended = Response.json({ received: 10, done: true })
    expect(await outcome(uploadFiles('roms', ['GBA'], [file]).promise)).toEqual({ files: [file.name] })
    expect(device.sends).toHaveLength(1)
  })

  it('gives up on a console that never keeps anything', async () => {
    device.cuts = Array(50).fill(0)
    const e = (await outcome(uploadFiles('roms', ['GBA'], [file]).promise)) as UploadError
    expect(e.kind).toBe('lost')
    expect(device.sends.length).toBeLessThan(15)
  })

  it('says when the file is already being sent', async () => {
    vi.stubGlobal('fetch', vi.fn(async () => Response.json({ error: 'x' }, { status: 409 })))
    const e = (await outcome(uploadFiles('roms', ['GBA'], [file]).promise)) as UploadError
    expect(e.kind).toBe('busy')
  })

  it('stops at once when the console refuses the PIN', async () => {
    for (const status of [401, 429]) {
      const send = vi.fn(async () => new Response('', { status }))
      vi.stubGlobal('localStorage', { removeItem: () => {} })
      vi.stubGlobal('fetch', send)
      const e = await outcome(uploadFiles('roms', ['GBA'], [file]).promise)
      expect(refusalOf(e)).not.toBeNull()
      expect(send).toHaveBeenCalledOnce()
    }
  })

  it('says when the file left this computer', async () => {
    const gone = new File(['0123456789'], 'gone.gba')
    gone.slice = () => ({ arrayBuffer: () => Promise.reject(new DOMException('gone')) }) as unknown as Blob
    const e = (await outcome(uploadFiles('roms', ['GBA'], [gone]).promise)) as UploadError
    expect(uploadErrorText(e, 'Failed')).toBe('Could not read gone.gba on this computer.')
  })

  it('never takes one file for another of the same name, size and date', async () => {
    const twin = new File(['0123456780'], file.name, { lastModified: 7 })
    await outcome(uploadFiles('roms', ['GBA'], [file]).promise)
    device.data = ''
    await outcome(uploadFiles('roms', ['GBA'], [twin]).promise)
    expect(new Set(device.asked).size).toBe(2)
  })

  it('stays on the page when the room cannot be read', async () => {
    const left = vi.fn()
    setConnectionErrorHandler(left)
    vi.stubGlobal('fetch', vi.fn().mockRejectedValue(new TypeError('offline')))
    const { free, refresh } = useFreeSpace()
    await refresh()
    expect(free.value).toBeNull()
    await expect(ensureRoom([file])).resolves.toBeUndefined()
    expect(left).not.toHaveBeenCalled()
    await expect(listVolumes()).rejects.toThrow()
    expect(left, 'the file manager still leaves').toHaveBeenCalledOnce()
  })

  it('stops when the card is full', async () => {
    device.reply = Response.json({ error: 'x' }, { status: 507 })
    const e = (await outcome(uploadFiles('roms', ['GBA'], [file]).promise)) as UploadError
    expect(uploadErrorText(e, 'Failed')).toBe('Not enough space on the card. Delete something, then send the file again.')
  })

  it('stops when cancelled while waiting', async () => {
    vi.stubGlobal('fetch', vi.fn().mockRejectedValue(new TypeError('offline')))
    const { promise, abort } = uploadFiles('roms', ['GBA'], [file])
    const settled = promise.catch((e: UploadError) => e.kind)
    await vi.advanceTimersByTimeAsync(500)
    abort()
    await vi.advanceTimersByTimeAsync(10)
    expect(await settled).toBe('cancelled')
  })

  it('refuses a batch the card cannot take before sending', async () => {
    device.free = 15
    await expect(ensureRoom([file])).resolves.toBeUndefined()
    const e = await ensureRoom([file, file]).catch((x: UploadError) => x)
    expect(uploadErrorText(e, 'Failed')).toBe('Not enough space on the card: 20 B to send, 15 B free. Nothing was sent.')
  })
})
