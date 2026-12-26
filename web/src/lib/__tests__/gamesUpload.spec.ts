import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { UploadError, uploadFiles } from '@/api/upload'
import GamesTab from '@/components/platform/GamesTab.vue'
import { i18n } from '@/i18n'
import { mountPage } from './mountPage'

vi.mock('@/api/upload', async (original) => ({ ...await original<typeof import('@/api/upload')>(), uploadFiles: vi.fn() }))

const routes = [{ path: '/platform/:tag', name: 'platform', component: { template: '<i />' } }]
let card: string[]
/** The console does not give its list. */
let busy: boolean
let page: Awaited<ReturnType<typeof mountPage>>

beforeEach(() => {
  card = []
  busy = false
  vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} })
  vi.stubGlobal('localStorage', { setItem: () => {}, removeItem: () => {}, getItem: () => null })
  vi.stubGlobal('fetch', vi.fn(async (url: string) => {
    if (/\/fs(\?|$)/.test(url)) return Response.json({ volumes: [{ totalBytes: 9, freeBytes: 9 }] })
    if (busy) return Response.json({ error: 'busy' }, { status: 503 })
    return Response.json({ games: card.map((rom, id) => ({ id, rom, displayName: rom, savesCount: 0, statesCount: 0, guidesCount: 0 })) })
  }))
})
afterEach(() => {
  page.close()
  vi.mocked(uploadFiles).mockReset()
  vi.unstubAllGlobals()
})

const open = async () => { page = await mountPage(GamesTab, routes, '/platform/GBA') }
const send = (...names: string[]) => page.act('doUpload', names.map(name => new File(['x'], name)))
/** Each file sent in turn reaches the card, or fails so. */
function sending(...ends: (UploadError | null)[]) {
  vi.mocked(uploadFiles).mockImplementation((_resource, _path, files) => {
    const end = ends.shift()
    if (!end) card = [...card, files[0]!.name]
    return { promise: end ? Promise.reject(end) : Promise.resolve({ files: [] }), abort: () => {} }
  })
}
/** With no game to show, `error` is drawn with the button that reads the list again. */
const shown = () => ({ games: page.inside().games.length, unread: page.inside().error, upload: page.inside().uploadError })

describe('a console with no game to show', () => {
  it('can be read again when the link is lost after a game arrived', async () => {
    await open()
    sending(null, new UploadError('lost'))
    await send('A.gba', 'B.gba')
    const lost = i18n.global.t('upload.lost')
    expect(shown()).toEqual({ games: 0, unread: i18n.global.t('platform.loadFailed'), upload: lost })
    await page.act('load')
    expect(shown()).toEqual({ games: 1, unread: null, upload: lost })
  })

  it('is not said to be empty when its list was never read', async () => {
    busy = true
    await open()
    const { unread } = shown()
    expect(unread).toBeTruthy()
    let during: unknown
    vi.mocked(uploadFiles).mockImplementation(() => {
      during = page.inside().error
      return { promise: Promise.reject(new UploadError('space')), abort: () => {} }
    })
    await send('A.gba')
    expect(during).toBe(unread)
    expect(shown()).toEqual({ games: 0, unread, upload: i18n.global.t('upload.full') })
  })

  it('has no word left of a failed reading once a game arrived', async () => {
    busy = true
    await open()
    busy = false
    sending(null)
    await send('A.gba')
    expect(shown()).toEqual({ games: 1, unread: null, upload: null })
  })

  it('is said to be empty when it was read so and nothing was sent', async () => {
    await open()
    sending(new UploadError('space'))
    await send('A.gba')
    expect(shown()).toEqual({ games: 0, unread: null, upload: i18n.global.t('upload.full') })
  })
})
