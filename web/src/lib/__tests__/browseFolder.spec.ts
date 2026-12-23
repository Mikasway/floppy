import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import BrowseView from '@/views/BrowseView.vue'
import { mountPage, settled } from './mountPage'

const sentTo: string[] = []
/** Holds what the test is about, an answer or the user's, until it is let go. */
let held: Promise<void>
let letGo: () => void
let answered: Promise<void>
vi.mock('@/api/upload', async (whole) => ({
  ...await whole<typeof import('@/api/upload')>(),
  ensureRoom: async () => {},
  uploadFiles: (_: string, folder: string[], [file]: File[]) => {
    sentTo.push([...folder, file!.name].join('/'))
    return { promise: held.then(() => ({ files: [file!.name] })), abort: () => {} }
  },
}))
vi.mock('@/lib/confirm', () => ({ confirm: async () => { await answered; return true } }))

const routes = [{ path: '/browse/:resource/:tag?', name: 'browse', component: { template: '<i />' } }]
const A = '/browse/fs/card?path=A'
const B = '/browse/fs/card?path=B'
let card: Record<string, string[]>
let asked: string[]
let refuse: boolean
let page: Awaited<ReturnType<typeof mountPage>>

const names = () => (page.inside().entries as { name: string }[]).map((e) => e.name)
async function open(path: string) {
  await page.router.push(path)
  await settled()
}
/** Does something in A, opens B before it is over, then lets it end. */
async function leaveDuring(name: string, ...args: unknown[]) {
  const done = page.act(name, ...args)
  await settled()
  await open(B)
  letGo()
  await done
  await settled()
}

beforeEach(async () => {
  refuse = false
  sentTo.length = 0
  asked = []
  card = { A: ['notes.txt', 'x.txt'], B: ['notes.txt', 'y.txt'] }
  held = new Promise((r) => { letGo = r })
  answered = Promise.resolve()
  vi.stubGlobal('localStorage', { setItem: () => {}, removeItem: () => {}, getItem: () => null })
  vi.stubGlobal('fetch', vi.fn(async (url: string, init?: RequestInit) => {
    const [, , , , folder, name] = decodeURIComponent(new URL(url, 'http://console').pathname).split('/')
    const method = init?.method ?? 'GET'
    if (method !== 'GET') {
      asked.push(`${method} ${[folder, name].filter(Boolean).join('/')}`)
      await held
      if (refuse) return new Response('{"error":"the card is read-only"}', { status: 500 })
      if (method !== 'PUT') card[folder!] = card[folder!]!.filter((n) => n !== name)
      return new Response('{"ok":true}')
    }
    const entries = (card[folder!] ?? []).map((n) => ({ name: n, type: 'file', size: 1 }))
    return new Response(JSON.stringify({ path: '', entries, volumes: [] }))
  }))
  page = await mountPage(BrowseView, routes, A)
})
afterEach(() => {
  page.close()
  vi.unstubAllGlobals()
})

describe('another folder opened before a change is over', () => {
  it('files sent together all go to the folder they were dropped in', async () => {
    await leaveDuring('doUpload', [new File([''], '1.png'), new File([''], '2.png')])
    expect(sentTo).toEqual(['card/A/1.png', 'card/A/2.png'])
    expect(names()).toEqual(['notes.txt', 'y.txt'])
  })

  it('a deletion confirmed afterwards takes the file that was shown', async () => {
    answered = held
    await leaveDuring('handleDelete', { name: 'notes.txt', type: 'file', size: 1 })
    expect(asked).toEqual(['DELETE A/notes.txt'])
    expect(card.B).toEqual(['notes.txt', 'y.txt'])
    expect(names()).toEqual(['notes.txt', 'y.txt'])
  })

  it('a file of the same name stays in the list of the other folder', async () => {
    // What is shown must come from the first reading of B, not from another one that hides the mistake.
    const done = page.act('handleDelete', { name: 'notes.txt', type: 'file', size: 1 })
    await settled()
    await open(B)
    const seen: string[][] = []
    const list = page.inside().entries
    letGo()
    await done
    seen.push(names())
    expect(page.inside().entries).toBe(list)
    expect(seen).toEqual([['notes.txt', 'y.txt']])
  })

  it.each([
    ['move', 'startMove', 'movingEntry'],
    ['rename', 'startRename', 'renamingEntry'],
  ])('the %s panel closes: its file is no longer shown', async (_, start, entry) => {
    await page.act(start, 'notes.txt')
    expect(page.inside()[entry]).toBe('notes.txt')
    await open(B)
    expect(page.inside()[entry]).toBeNull()
  })

  it.each([
    ['move', 'startMove', 'confirmMove', 'moveBrowsePath', []],
    ['rename', 'startRename', 'confirmRename', 'renameValue', 'new.txt'],
  ])('a %s that ends then leaves the other list alone', async (_, start, confirm, field, value) => {
    await page.act(start, 'notes.txt')
    page.inside()[field] = value
    const done = page.act(confirm)
    await settled()
    await open(B)
    const list = page.inside().entries
    letGo()
    await done
    expect(asked).toEqual(['PATCH A/notes.txt'])
    expect(page.inside().entries).toBe(list)
  })

  it.each([
    ['move', 'startMove', 'confirmMove', 'moveBrowsePath', []],
    ['rename', 'startRename', 'confirmRename', 'renameValue', 'new.txt'],
  ])('a %s refused then is still told', async (_, start, confirm, field, value) => {
    refuse = true
    await page.act(start, 'notes.txt')
    page.inside()[field] = value
    await leaveDuring(confirm)
    expect(page.inside().listError).not.toBe('')
  })

  it('a file moved to that other folder shows there', async () => {
    await page.act('startMove', 'x.txt')
    page.inside().moveBrowsePath = ['B']
    const done = page.act('confirmMove')
    await settled()
    await open(B)
    card.B!.push('x.txt')
    letGo()
    await done
    expect(names()).toContain('x.txt')
  })

  it('a folder opened before it is deleted is read again', async () => {
    card['A/Old'] = ['z.txt']
    const done = page.act('handleDelete', { name: 'Old', type: 'dir', size: 0 })
    await settled()
    await open('/browse/fs/card?path=A/Old')
    const list = page.inside().entries
    letGo()
    await done
    expect(page.inside().entries).not.toBe(list)
  })

  it.each([
    ['move', 'startMove', 'confirmMove', 'moveBrowsePath', []],
    ['rename', 'startRename', 'confirmRename', 'renameValue', 'new.txt'],
  ])('a %s asked twice is sent once, and no failure is told', async (_, start, confirm, field, value) => {
    await page.act(start, 'notes.txt')
    page.inside()[field] = value
    const done = Promise.all([page.act(confirm), page.act(confirm)])
    letGo()
    await done
    expect(asked).toEqual(['PATCH A/notes.txt'])
    expect(page.inside().listError).toBe('')
  })

  it('files sent elsewhere are not said to be here', async () => {
    await leaveDuring('doUpload', [new File([''], '1.png')])
    expect(page.inside().uploadResult).toEqual([])
  })

  it('a refusal names the file and its folder', async () => {
    refuse = true
    await leaveDuring('handleDelete', { name: 'notes.txt', type: 'file', size: 1 })
    expect(page.inside().listError).toMatch(/^A\/notes\.txt · /)
  })

  it('a rename that ends leaves the panel of another file open', async () => {
    await page.act('startRename', 'notes.txt')
    page.inside().renameValue = 'new.txt'
    const done = page.act('confirmRename')
    await settled()
    await page.act('startRename', 'x.txt')
    letGo()
    await done
    expect(page.inside().renamingEntry).toBe('x.txt')
  })

  it('a folder created then does not take the user away', async () => {
    page.inside().newFolderName = 'New'
    await leaveDuring('handleCreateFolder')
    expect(asked).toEqual(['PUT A/New'])
    expect(page.at()).toBe(B)
  })
})
