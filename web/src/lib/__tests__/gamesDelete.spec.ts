import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import GamesTab from '@/components/platform/GamesTab.vue'
import { i18n } from '@/i18n'
import { mountPage, settled } from './mountPage'

const routes = [{ path: '/platform/:tag', name: 'platform', component: { template: '<i />' } }]
const row = (rom: string, id: number) => ({ id, rom, displayName: rom.slice(0, -4), savesCount: 0, statesCount: 0, guidesCount: 0 })
/** The games of the console, known by their place in the list. */
let card: string[]
let deleted: string[]
/** The files really touched. */
let touched: string[]
let refused: boolean
let renamed: () => void | Promise<void>
/** Holds what is read from now on, until each is let go. */
let waiting: (() => void)[] | undefined
/** No room left on the card. */
let full: boolean
/** Holds every deletion until it is let go. */
let held: Promise<void>
let letGo: () => void
let page: Awaited<ReturnType<typeof mountPage>>

beforeEach(async () => {
  card = ['Bomberman.gba', 'Castlevania.gba', 'Zelda.gba']
  deleted = []
  touched = []
  refused = false
  renamed = () => {}
  waiting = undefined
  full = false
  held = new Promise((r) => { letGo = r })
  vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} })
  vi.stubGlobal('localStorage', { setItem: () => {}, removeItem: () => {}, getItem: () => null })
  vi.stubGlobal('fetch', vi.fn(async (url: string, init?: RequestInit) => {
    const { pathname, searchParams } = new URL(url, 'http://console')
    if (!init?.method || init.method === 'GET') {
      const games = card.map(row)
      if (waiting) await new Promise<void>((r) => { waiting!.push(r) })
      return Response.json({ games, volumes: [{ totalBytes: 9, freeBytes: full ? 0 : 9 }] })
    }
    touched.push(searchParams.get('rom')!)
    if (init.method !== 'DELETE') {
      await renamed()
      return Response.json({ ok: true })
    }
    deleted.push(`${pathname.split('/').slice(-2).join('/')}${searchParams.has('purge') ? ' with its saves' : ''}`)
    await held
    return refused ? Response.json({ error: 'x' }, { status: 500 }) : Response.json({ ok: true })
  }))
  page = await mountPage(GamesTab, routes, '/platform/GBA')
  for (const id of [0, 1]) page.inside().selectedGameIds.add(id)
  page.inside().deletePromptOpen = true
})
afterEach(() => {
  page.close()
  vi.unstubAllGlobals()
})

/** An upload refused at once. Its word is all the user has to know of it. */
async function failUpload() {
  full = true
  await page.act('doUpload', [new File(['New'], 'New.gba')])
  const { error, uploadError } = page.inside()
  expect(uploadError ?? error).toBeTruthy()
  return uploadError ?? error
}
const words = () => [page.inside().uploadError, page.inside().error].filter(Boolean)

describe('games deleted together', () => {
  it('all keep their saves, even when the box is ticked meanwhile', async () => {
    const done = page.act('onDelete')
    await settled()
    page.inside().purge = true
    letGo()
    await done
    expect(deleted).toEqual(['GBA/1', 'GBA/0'])
  })

  it('all lose their saves, even when the box is cleared meanwhile', async () => {
    page.inside().purge = true
    const done = page.act('onDelete')
    await settled()
    page.inside().purge = false
    letGo()
    await done
    expect(deleted).toEqual(['GBA/1 with its saves', 'GBA/0 with its saves'])
  })

  it('are asked for once, whatever is pressed again', async () => {
    const done = Promise.all([page.act('onDelete'), page.act('onDelete')])
    await settled()
    letGo()
    await done
    expect(deleted).toEqual(['GBA/1', 'GBA/0'])
  })

  it('all go from the console they were picked on', async () => {
    const done = page.act('onDelete')
    await settled()
    await page.router.push('/platform/GB')
    letGo()
    await done
    expect(deleted).toEqual(['GBA/1', 'GBA/0'])
  })

  it('keep the question open until it is done', async () => {
    const done = page.act('onDelete')
    await settled()
    page.inside().closeDelete()
    expect(page.inside().deletePromptOpen).toBe(true)
    letGo()
    await done
    expect(page.inside().deletePromptOpen).toBe(false)
  })

  it('leave no word of a failure before', async () => {
    refused = true
    letGo()
    await page.act('onDelete')
    expect(page.inside().error).toBeTruthy()
    refused = false
    page.inside().selectedGameIds.add(2)
    await page.act('askDelete')
    await page.act('onDelete')
    expect(page.inside().error).toBeNull()
  })

  it('leave the word of an upload that failed behind the question', async () => {
    await page.act('askDelete')
    const failed = await failUpload()
    letGo()
    await page.act('onDelete')
    expect(deleted).toHaveLength(2)
    expect(words()).toEqual([failed])
  })

  it('leave it too when they are refused', async () => {
    await page.act('askDelete')
    const failed = await failUpload()
    refused = true
    letGo()
    await page.act('onDelete')
    expect(words()).toEqual([failed, i18n.global.t('platform.deleteFailed')])
  })
})

describe('games picked before the list changes places', () => {
  beforeEach(async () => {
    letGo()
    // Sent meanwhile, and first in the list.
    card = ['Advance Wars.gba', ...card]
  })

  it('are still those deleted', async () => {
    await page.act('reload')
    await page.act('onDelete')
    expect(touched).toEqual(['Castlevania.gba', 'Bomberman.gba'])
  })

  it('are no more picked once they are gone', async () => {
    card = ['Advance Wars.gba', 'Castlevania.gba', 'Zelda.gba']
    await page.act('reload')
    await page.act('onDelete')
    expect(touched).toEqual(['Castlevania.gba'])
  })

  it('are still the one renamed', async () => {
    page.inside().selectedGameIds.delete(1)
    await page.act('reload')
    await page.act('onRename', 'Dynablaster')
    expect(touched).toEqual(['Bomberman.gba'])
  })

  it('say so, and close the question, once none is left', async () => {
    card = ['Advance Wars.gba', 'Zelda.gba']
    await page.act('reload')
    expect(page.inside().deletePromptOpen).toBe(false)
    expect(page.inside().error).toBe(i18n.global.t('platform.staleList'))
    expect(touched).toEqual([])
  })

  it('say so, and do not ask for the name of the next one picked', async () => {
    page.inside().deletePromptOpen = false
    page.inside().selectedGameIds.delete(1)
    page.inside().renamePromptOpen = true
    card = ['Advance Wars.gba', 'Castlevania.gba', 'Zelda.gba']
    await page.act('reload')
    expect(page.inside().renamePromptOpen).toBe(false)
    expect(page.inside().error).toBe(i18n.global.t('platform.staleList'))
  })

  it('say nothing of the one just renamed', async () => {
    page.inside().deletePromptOpen = false
    page.inside().selectedGameIds.delete(1)
    page.inside().renamePromptOpen = true
    renamed = () => { card = ['Castlevania.gba', 'Dynablaster.gba', 'Zelda.gba'] }
    await page.act('onRename', 'Dynablaster')
    expect(page.inside().renamePromptOpen).toBe(false)
    expect(page.inside().error).toBeNull()
  })

  it('are not joined by the neighbour of one still held down', async () => {
    let hold: (() => void) | undefined
    vi.stubGlobal('window', { setTimeout: (job: () => void) => { hold = job; return 7 }, removeEventListener: () => {} })
    vi.stubGlobal('clearTimeout', () => { hold = undefined })
    page.inside().startPressGame(2)
    expect(hold).toBeDefined()
    await page.act('reload')
    hold?.()
    expect([...page.inside().selectedGameIds]).toEqual([1, 2])
    // Let go: a finger clicks whichever game is under it by now.
    page.inside().selectMode = true
    await page.act('cancelPress')
    await page.act('handleGameClick', 2, { detail: 1 })
    expect([...page.inside().selectedGameIds]).toEqual([1, 2])
    // A key has no press before its click.
    await page.act('handleGameClick', 3, { detail: 0 })
    expect([...page.inside().selectedGameIds]).toEqual([1, 2, 3])
  })
})

describe('a game held long enough to be picked, when the list changes', () => {
  it('does not take the next key for its release', async () => {
    let hold = () => {}
    vi.stubGlobal('window', { setTimeout: (job: () => void) => { hold = job; return 7 }, removeEventListener: () => {} })
    vi.stubGlobal('clearTimeout', () => {})
    page.inside().deletePromptOpen = false
    page.inside().selectedGameIds.clear()
    page.inside().startPressGame(2, { timeStamp: 0 })
    hold()
    await page.act('reload')
    await page.act('handleGameClick', 2, { detail: 1, timeStamp: 600 })
    expect([...page.inside().selectedGameIds]).toEqual([2])
    await page.act('handleGameClick', 0, { detail: 0, timeStamp: 900 })
    expect([...page.inside().selectedGameIds]).toEqual([2, 0])
  })
})

describe('a game renamed', () => {
  beforeEach(() => {
    page.inside().deletePromptOpen = false
    page.inside().selectMode = true
    page.inside().selectedGameIds.delete(1)
    page.inside().renamePromptOpen = true
    renamed = () => { card = ['Castlevania.gba', 'Dynablaster.gba', 'Zelda.gba'] }
  })

  it('leaves what is picked while the list is read again', async () => {
    waiting = []
    const done = page.act('onRename', 'Dynablaster')
    await settled()
    expect(page.inside().selectMode).toBe(false)
    page.inside().toggleSelectMode()
    page.inside().selectedGameIds.add(2)
    await page.act('askDelete')
    waiting[0]!()
    await done
    expect([...page.inside().selectedGameIds]).toEqual([2])
    expect(page.inside().deletePromptOpen).toBe(true)
  })

  it('leaves what is picked once its question was closed', async () => {
    let answer = () => {}
    const moved = renamed
    renamed = async () => { await new Promise<void>((r) => { answer = r }); moved() }
    const done = page.act('onRename', 'Dynablaster')
    await settled()
    page.inside().renamePromptOpen = false
    page.inside().selectedGameIds.add(2)
    await page.act('askDelete')
    answer()
    await done
    expect([...page.inside().selectedGameIds]).toEqual([2])
    expect(page.inside().deletePromptOpen).toBe(true)
  })

  it('is not said to be gone by a list read before the answer', async () => {
    let answer = () => {}
    const moved = renamed
    renamed = async () => { moved(); await new Promise<void>((r) => { answer = r }) }
    const done = page.act('onRename', 'Dynablaster')
    await settled()
    await page.act('reload')
    expect(page.inside().renamePromptOpen).toBe(false)
    expect(page.inside().selectMode).toBe(false)
    answer()
    await done
    expect(words()).toEqual([])
  })

  it('is said to be gone when it is the question to delete that closes', async () => {
    let answer = () => {}
    const moved = renamed
    renamed = async () => { moved(); await new Promise<void>((r) => { answer = r }) }
    const done = page.act('onRename', 'Dynablaster')
    await settled()
    page.inside().renamePromptOpen = false
    await page.act('askDelete')
    await page.act('reload')
    expect(page.inside().deletePromptOpen).toBe(false)
    expect(page.inside().error).toBe(i18n.global.t('platform.staleList'))
    answer()
    await done
  })

  it('leaves the word of an upload that failed behind the question', async () => {
    const failed = await failUpload()
    await page.act('onRename', 'Dynablaster')
    expect(words()).toEqual([failed])
  })

  it('that is gone is still said so when the upload that hid it fails', async () => {
    const held: (() => void)[] = waiting = []
    const upload = failUpload()
    await settled()
    waiting = undefined
    card = ['Castlevania.gba', 'Zelda.gba']
    await page.act('reload')
    for (const letGo of held) letGo()
    const failed = await upload
    expect(words()).toEqual([failed, i18n.global.t('platform.staleList')])
  })
})
