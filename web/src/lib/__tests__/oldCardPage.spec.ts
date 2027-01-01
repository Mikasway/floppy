import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { BagError, type BagChanges } from '@/api/bag'
import MovingBag from '@/components/tools/MovingBag.vue'
import OldCard from '@/components/tools/OldCard.vue'
import OldCardDialog from '@/components/tools/OldCardDialog.vue'
import { i18n } from '@/i18n'
import en from '@/i18n/en'
import fr from '@/i18n/fr'
import { bagErrorText, bagStopLines, bagStopText, bagStopTitle } from '@/lib/bag'
import { mountPage, settled } from './mountPage'

const none = { favorites: 0, finished: 0, recents: 0 }
const nothing: BagChanges = {
  saves_new: 0, saves_same: 3, saves_replaced: [], lists_added: none, lists_left: none, settings_replaced: 0, ignored: 0, hidden_kept: 0,
}
const zelda = { name: 'Zelda', platform: 'GBA', restorable: true }
const seen = { ...nothing, saves_new: 1, saves_replaced: [zelda], skipped: 0, room_for_all: true, id: 'a b' }
const text = en.tools.oldCard
const routes = [{ path: '/dashboard/tools', name: 'tools', component: { template: '<i />' } }]

let calls: string[]
let bags: Blob[]
let answer: () => Response
let holdSend: Promise<void> | undefined

class FakeXhr extends EventTarget {
  upload = new EventTarget()
  status = 200
  responseText = JSON.stringify(seen)
  open(method: string, url: string) { calls.push(`${method} ${url}`) }
  setRequestHeader() {}
  abort() { this.dispatchEvent(new Event('abort')) }
  async send(body: Blob) {
    bags.push(body)
    await holdSend
    this.upload.dispatchEvent(Object.assign(new Event('progress'), { loaded: body.size }))
    this.dispatchEvent(new Event('load'))
  }
}

const file = (path: string, data = 'save') => Object.defineProperty(new File([data], path.split('/').pop()!), 'webkitRelativePath', { value: path })
const card = () => [file('E:/gba/Zelda.srm'), file('E:/gba/Zelda.gba')]

beforeEach(() => {
  i18n.global.locale.value = 'en'
  calls = []
  bags = []
  holdSend = undefined
  answer = () => Response.json({ ...nothing, ok: true, files: 1, saves_new: 1, saves_kept: [zelda] })
  vi.stubGlobal('localStorage', { setItem: () => {}, removeItem: () => {}, getItem: () => null })
  vi.stubGlobal('XMLHttpRequest', FakeXhr)
  vi.stubGlobal('fetch', vi.fn(async (url: string, init?: RequestInit) => {
    calls.push(`${init?.method ?? 'GET'} ${url}`)
    return init?.method === 'DELETE' ? Response.json({ ok: true }) : answer()
  }))
})
afterEach(() => {
  vi.unstubAllGlobals()
  i18n.global.locale.value = 'en'
})

describe('an old card on the page', () => {
  const open = () => mountPage(OldCard, routes, '/dashboard/tools')

  it('sends only its saves, and leaves those of the console as they are unless told', async () => {
    for (const [keep, asked] of [[true, 'POST /api/bag?apply=a%20b&keep'], [false, 'POST /api/bag?apply=a%20b']] as const) {
      calls = []
      const page = await open()
      await page.act('take', card())
      expect([page.inside().step, calls]).toEqual(['preview', ['POST /api/bag?keep']])
      await page.act('apply', keep)
      expect([page.inside().step, calls[1]]).toEqual(['done', asked])
      page.close()
    }
    const sent = new TextDecoder().decode(await bags[0]!.arrayBuffer())
    expect(sent).toContain('Saves/GBA/Zelda.srm')
    expect(sent).not.toContain('Zelda.gba')
  })

  it('says so when it has nothing to take, or was taken out', async () => {
    const page = await open()
    await page.act('take', [file('E:/photos/a.jpg')])
    expect([page.inside().step, page.inside().error]).toEqual(['idle', text.none])
    const gone = Object.assign(file('E:/gba/Zelda.srm'), { arrayBuffer: () => Promise.reject(new DOMException('gone', 'NotFoundError')) })
    await page.act('take', [gone])
    expect([page.inside().step, page.inside().error, calls]).toEqual(['idle', text.unread, []])
    page.close()
  })

  it('sends nothing once the page was left during the reading', async () => {
    let go = () => {}
    const slow = Object.assign(file('E:/gba/Zelda.srm'), { arrayBuffer: () => new Promise((r) => { go = () => r(new ArrayBuffer(1)) }) })
    const page = await open()
    const reading = page.act('take', [slow])
    await settled()
    expect([page.inside().step, page.inside().busy]).toEqual(['reading', true])
    page.close()
    go()
    await reading
    expect(calls).toEqual([])
  })

  it('and the moving bag wait for each other: the console holds one', async () => {
    let go = () => {}
    holdSend = new Promise((r) => { go = r })
    const [old, bag] = [await open(), await mountPage(MovingBag, routes, '/dashboard/tools')]
    const first = old.act('take', card())
    await settled()
    expect(bag.inside().busy).toBe(true)
    await bag.act('send', new File(['0'], 'bag.zip'))
    expect(calls).toEqual(['POST /api/bag?keep'])
    go()
    await first
    // Its dialog is open: the console still has its bag.
    expect(bag.inside().busy).toBe(true)
    await old.act('close')
    expect(bag.inside().busy).toBe(false)
    old.close()
    bag.close()
  })
})

describe('the choice between two saves', () => {
  const dialog = (changes: object, step = 'preview') => mountPage(OldCardDialog, routes, '/dashboard/tools', { step, changes: { ...nothing, ...changes } })

  it('keeps those of the console until the user says otherwise', async () => {
    const page = await dialog(seen)
    expect([page.inside().keep, page.inside().title]).toEqual([true, text.previewTitle])
    expect(page.inside().counts.map((c: { key: string }) => c.key)).toEqual(['savesAdded'])
  })

  it('has nothing to say when all is there already, but shows a save that differs', async () => {
    expect((await dialog({})).inside().title).toBe(text.nothingTitle)
    expect((await dialog({ saves_replaced: [zelda] })).inside().title).toBe(text.previewTitle)
  })

  it('has something to bring when only the play time or a status changes', async () => {
    for (const changes of [{ played: true }, { statuses_added: 1 }]) {
      const page = await dialog(changes)
      expect([page.inside().title, page.inside().brings]).toEqual([text.previewTitle, true])
    }
    expect((await dialog({ saves_replaced: [zelda] })).inside().brings).toBe(false)
  })

  it('is not offered without the room for it', async () => {
    expect((await dialog({ ...seen, room_for_all: false })).inside().noRoom).toBe(true)
    expect((await dialog(seen)).inside().noRoom).toBe(false)
  })

  it('counts as one what the page and the console left out', async () => {
    expect((await dialog({ ...seen, ignored: 1, skipped: 2 })).inside().leftOut).toEqual(['3 files on the old card cannot be brought over and are left out.'])
  })
})

describe('the words for an old card', () => {
  const codes = ['not_a_bag', 'newer', 'damaged', 'too_big', 'no_room', 'game_seated', 'save_waiting', 'no_bag', 'other_bag', 'closing', 'card', 'lost', 'unread', 'something new']
  const lists = ['favorites', 'finished', 'recents'].map((list) => `Config/${list}.txt`)

  it('never speak of a bag, which the user has not seen', () => {
    for (const locale of ['en', 'fr'] as const) {
      i18n.global.locale.value = locale
      const said = codes.filter((code) => code !== 'newer').flatMap((code) => (['send', 'apply'] as const).map((step) => bagErrorText(new BagError(code), step, 'oldCard')))
      for (const path of lists) said.push(bagErrorText(new BagError('list_too_long', { path }), 'send', 'oldCard'))
      for (const code of [...codes, 'list_too_long']) {
        for (const at of [zelda, null]) {
          for (const files of [0, 1, 5]) {
            const e = new BagError(code, { path: lists[0], stopped: { files, at, mixed: files === 5, resume_aside: true } })
            said.push(bagStopTitle(e, 'oldCard'), bagStopText(e, 'oldCard'), ...bagStopLines(e, 'oldCard'))
          }
        }
      }
      for (const line of said) {
        expect(line).not.toMatch(/\bbag\b|\bsacs?\b|unpack|rentr[ée]/i)
        expect(line).not.toContain('tools.')
      }
    }
  })

  it('count in both languages', () => {
    const { t } = i18n.global
    expect([1, 60].map((n) => t('tools.oldCard.choice', n))).toEqual(['1 game has another save on the console', '60 games have another save on the console'])
    i18n.global.locale.value = 'fr'
    expect([1, 60].map((n) => t('tools.oldCard.keep', n))).toEqual(['Garder celle de la console', 'Garder celles de la console'])
    expect(t('tools.oldCard.keepNote', 60)).toBe('Les 60 de l\'ancienne carte ne sont pas reprises.')
    expect([0, 1, 5].map((n) => t('tools.oldCard.stoppedCount', n))).toEqual(['Aucun fichier n\'est repris.', '1 fichier est déjà repris.', '5 fichiers sont déjà repris.'])
    expect(t('tools.oldCard.withoutGame', 1)).toMatch(/^1 sauvegarde n'a pas son jeu/)
    expect(fr.tools.oldCard.confirm).toBe('Reprendre')
  })
})
