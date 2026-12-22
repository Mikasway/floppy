import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { refusalOf, setConnectionErrorHandler } from '@/api/client'
import { uploadGameArt, uploadGameGuide, uploadGameSave } from '@/api/gameUpload'
import { uploadErrorText } from '@/lib/uploadError'

const file = new File(['0123'], 'Émeraude & co.sav')
const leave = vi.fn()

beforeEach(() => setConnectionErrorHandler(leave))
afterEach(() => {
  leave.mockReset()
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

function answers(status: number, error = 'x') {
  vi.stubGlobal('fetch', vi.fn(async () => Response.json({ error }, { status })))
}

async function told(sent: Promise<unknown>): Promise<string> {
  return uploadErrorText(await sent.catch((e: unknown) => e), 'Upload failed')
}

describe('uploads from the page of a game', () => {
  it('sends the bytes and reads the answer', async () => {
    const send = vi.fn(async (_path: string, _init: RequestInit) => Response.json({ ok: true, resumeCores: ['mgba'] }))
    vi.stubGlobal('fetch', send)
    expect(await uploadGameSave('GBA', 8, file)).toEqual({ ok: true, resumeCores: ['mgba'] })
    const [path, init] = send.mock.calls[0]!
    expect(path).toBe('/api/games/GBA/8/saves?name=%C3%89meraude%20%26%20co.sav')
    expect((init.body as ArrayBuffer).byteLength).toBe(4)
  })

  it('says each refusal in words', async () => {
    answers(413)
    expect(await told(uploadGameGuide('GBA', 8, file))).toBe('This file is too big. Nothing was changed on the card.')
    answers(507)
    expect(await told(uploadGameSave('GBA', 8, file))).toBe('Not enough space on the card.')
    answers(503)
    expect(await told(uploadGameSave('GBA', 8, file))).toContain('The console is busy')
    answers(400, 'label must be a png')
    expect(await told(uploadGameArt('GBA', 8, file))).toBe('Upload failed: label must be a png')
  })

  it('stays on the page to say that the link was cut', async () => {
    vi.stubGlobal('fetch', vi.fn().mockRejectedValue(new TypeError('offline')))
    const text = await told(uploadGameSave('GBA', 8, file))
    expect(text).toContain('The console stopped answering')
    expect(text).not.toContain('resume')
    expect(leave).not.toHaveBeenCalled()
  })

  it('does not wait forever for a link that died in silence', async () => {
    vi.useFakeTimers()
    vi.stubGlobal('fetch', vi.fn((_path: string, init: RequestInit) => new Promise((_, reject) => {
      init.signal!.addEventListener('abort', () => reject(new DOMException('late', 'AbortError')))
    })))
    const text = told(uploadGameSave('GBA', 8, file))
    await vi.advanceTimersByTimeAsync(200_000)
    expect(await text).toContain('The console stopped answering')
  })

  it('leaves a refused PIN to the login page', async () => {
    vi.stubGlobal('localStorage', { removeItem: () => {} })
    answers(429)
    const e = await uploadGameSave('GBA', 8, file).catch((x: unknown) => x)
    expect(refusalOf(e)).toBe('Locked')
  })
})
