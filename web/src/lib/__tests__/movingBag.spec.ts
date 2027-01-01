import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { applyBag, BagError, downloadBag, MAX_BAG, sendBag, type BagChanges } from '@/api/bag'
import { setUnauthorizedHandler } from '@/api/client'
import BagDialog from '@/components/tools/BagDialog.vue'
import MovingBag from '@/components/tools/MovingBag.vue'
import { i18n } from '@/i18n'
import en from '@/i18n/en'
import { bagCounts, bagErrorText, bagLeftOut, bagStopDoubt, bagStopLines, bagStopNext, bagStopText, bagStopTitle, oldSavesText } from '@/lib/bag'
import { toastState } from '@/lib/toast'
import { mountPage, settled } from './mountPage'

const none = { favorites: 0, finished: 0, recents: 0 }
const nothing: BagChanges = {
  saves_new: 0, saves_same: 3, saves_replaced: [], lists_added: none, lists_left: none, settings_replaced: 0, ignored: 0, hidden_kept: 0,
}
const seen = { ...nothing, saves_new: 2, skipped: 0, id: 'a b' }
const zelda = { name: 'Zelda', platform: 'GBA', restorable: true }

let calls: string[]
let answers: Record<string, () => Response>
let sent: { status: number; body: string } | 'cut'
let holdSend: Promise<void> | undefined
let holdCheck: Promise<void> | undefined

class FakeXhr extends EventTarget {
  upload = new EventTarget()
  status = 0
  responseText = ''
  open(method: string, url: string) { calls.push(`${method} ${url}`) }
  setRequestHeader() {}
  abort() { this.dispatchEvent(new Event('abort')) }
  async send(body: Blob) {
    const half = Object.assign(new Event('progress'), { loaded: body.size / 2 })
    this.upload.dispatchEvent(half)
    await holdSend
    if (sent === 'cut') return this.dispatchEvent(new Event('error'))
    this.upload.dispatchEvent(Object.assign(new Event('progress'), { loaded: body.size }))
    await holdCheck
    this.status = sent.status
    this.responseText = sent.body
    this.dispatchEvent(new Event('load'))
  }
}

const refusal = (status: number, body: unknown) => () => Response.json(body, { status })
const bag = new File(['0123456789'], 'floppy-bag.zip')
const big = (size: number) => Object.defineProperty(new File(['x'], 'big.zip'), 'size', { value: size })
const why = (p: Promise<unknown>) => p.then(() => { throw new Error('it went through') }, (e: BagError) => e)

beforeEach(() => {
  i18n.global.locale.value = 'en'
  calls = []
  sent = { status: 200, body: JSON.stringify(seen) }
  holdSend = undefined
  holdCheck = undefined
  toastState.message = null
  answers = { DELETE: () => Response.json({ ok: true }), POST: () => Response.json({ ...nothing, ok: true, files: 2, saves_new: 2 }) }
  vi.stubGlobal('localStorage', { setItem: () => {}, removeItem: () => {}, getItem: () => null })
  vi.stubGlobal('XMLHttpRequest', FakeXhr)
  vi.stubGlobal('fetch', vi.fn(async (url: string, init?: RequestInit) => {
    if (init?.signal?.aborted) throw new DOMException('left', 'AbortError')
    const method = init?.method ?? 'GET'
    calls.push(`${method} ${url}`)
    const answer = answers[url] ?? answers[method]
    if (!answer) throw new TypeError('no link')
    return answer()
  }))
})
afterEach(() => {
  vi.unstubAllGlobals()
  i18n.global.locale.value = 'en'
})

describe('the moving bag, asked of the console', () => {
  it('is saved under the name the console gives it, and says what is missing from it', async () => {
    const clicked: string[] = []
    const a = { href: '', download: '', click() { clicked.push(this.download) }, remove() {} }
    vi.stubGlobal('document', { createElement: () => a, body: { appendChild: () => {} } })
    answers.GET = () => new Response('zip', {
      headers: { 'Content-Disposition': 'attachment; filename="floppy-bag-2026-12-24.zip"', 'X-Floppy-Skipped': '2' },
    })
    expect(await downloadBag()).toEqual({ name: 'floppy-bag-2026-12-24.zip', skipped: 2 })
    expect(clicked).toEqual(['floppy-bag-2026-12-24.zip'])
  })

  it('is sent with its progress, then unpacked by its id', async () => {
    const pct: number[] = []
    expect(await sendBag(bag, (p) => pct.push(p))).toEqual(seen)
    await applyBag(seen.id)
    expect(pct).toEqual([50, 100])
    expect(calls).toEqual(['POST /api/bag', 'POST /api/bag?apply=a%20b'])
  })

  it('is not sent when it is bigger than any the console takes', async () => {
    expect((await why(sendBag(big(MAX_BAG + 1)))).code).toBe('too_big')
    expect(calls).toEqual([])
  })

  it('has the console asked first when it is too long for a refusal to come back', async () => {
    const card = (freeBytes: number) => () => Response.json({ volumes: [{ totalBytes: 1e12, freeBytes }] })
    answers['/api/fs'] = card(5)
    expect(await why(sendBag(big(100e6)))).toMatchObject({ code: 'no_room', need: 100e6, free: 5 })
    answers['/api/fs'] = card(1e11)
    answers.POST = refusal(409, { error: 'x', code: 'game_seated' })
    expect((await why(sendBag(big(100e6)))).code).toBe('game_seated')
    answers.POST = refusal(400, { error: 'x', code: 'not_a_bag' })
    expect(await sendBag(big(100e6))).toEqual(seen)
  })

  it.each(['/api/fs', 'POST'])('is not sent once the user left during the question to %s', async (asked) => {
    const left = new AbortController()
    answers['/api/fs'] = () => Response.json({ volumes: [] })
    answers.POST = refusal(400, { error: 'x', code: 'not_a_bag' })
    const answer = answers[asked]!
    answers[asked] = () => { left.abort(); return answer() }
    expect((await why(sendBag(big(100e6), undefined, left.signal))).code).toBe('lost')
    expect(calls).toEqual(asked === 'POST' ? ['GET /api/fs', 'POST /api/bag'] : ['GET /api/fs'])
  })

  it('tells a cut link from a refused PIN', async () => {
    sent = 'cut'
    expect((await why(sendBag(bag))).code).toBe('lost')
    delete answers.POST
    expect((await why(applyBag('a'))).code).toBe('lost')
    const left: string[] = []
    setUnauthorizedHandler((r) => left.push(r))
    answers.POST = refusal(401, {})
    expect((await why(applyBag('a'))).message).toBe('Unauthorized')
    expect(left).toEqual(['Unauthorized'])
  })

  it('tells where it stopped', async () => {
    const at = { ...zelda, restorable: false }
    answers.POST = refusal(507, { error: 'x', code: 'stopped', reason: 'no_room', files: 4, mixed: true, resume_aside: false, at })
    const e = await why(applyBag('a'))
    expect(e).toMatchObject({ code: 'no_room', stopped: { files: 4, mixed: true, resume_aside: false, at } })
    expect(bagStopText(e)).toBe('There is not enough room left on the card for the Zelda (GBA) save.')
  })

  it('guesses no cause when it stopped at no save', async () => {
    const stopped = async (more: object) => {
      answers.POST = refusal(500, { error: 'x', code: 'stopped', mixed: false, resume_aside: false, at: null, ...more })
      return bagStopText(await why(applyBag('a')))
    }
    expect(await stopped({ reason: 'card', files: 5 })).toBe('The card reported an error: the files already unpacked may not all be stored.')
    expect(await stopped({ reason: 'card', files: 0 })).toBe('The card reported an error.')
    expect(await stopped({ reason: 'unread', files: 0, path: 'Saves/GBA/Zelda.sav' })).toBe('The console could not read Saves/GBA/Zelda.sav on the card.')
    i18n.global.locale.value = 'fr'
    expect(await stopped({ reason: 'card', files: 5 })).toBe('La carte a signalé une erreur : les fichiers déjà rentrés ne sont peut-être pas tous enregistrés.')
  })
})

describe('the words for a bag', () => {
  const codes = [
    'not_a_bag', 'newer', 'damaged', 'too_big', 'no_room', 'card', 'closing', 'interrupted',
    'game_seated', 'save_waiting', 'no_bag', 'other_bag', 'lost',
  ]

  it.each(['en', 'fr'] as const)('has its own for every refusal, in %s', (lang) => {
    i18n.global.locale.value = lang
    for (const step of ['pack', 'send', 'apply'] as const) {
      const vague = bagErrorText(new BagError('something new'), step)
      for (const code of codes) {
        const said = bagErrorText(new BagError(code), step)
        expect(said, code).not.toBe(vague)
        expect(said, code).not.toMatch(/tools\.|_|\{/)
      }
    }
    for (const code of [...codes, 'unread', 'something new']) {
      for (const at of [zelda, null]) {
        const said = bagStopText(new BagError(code, { stopped: { files: 1, at, mixed: false, resume_aside: false } }))
        expect(said, code).not.toMatch(/tools\.|_|\{/)
      }
    }
  })

  it.each(['en', 'fr'] as const)('says what to do next, by what stopped it, in %s', (lang) => {
    i18n.global.locale.value = lang
    const stop = (code: string, path = '') =>
      new BagError(code, { path, stopped: { files: 1, at: code === 'too_big' ? zelda : null, mixed: false, resume_aside: false } })
    const next = ['no_room', 'closing', 'unread', 'too_big', 'card'].map((code) => bagStopNext(stop(code)))
    next.push(bagStopNext(stop('list_too_long', 'Config/favorites.txt')))
    expect(new Set(next).size).toBe(6)
    for (const said of next) {
      expect(said).toContain(lang === 'fr' ? 'le même sac\u00a0: il reprend là où il s\'est arrêté.' : 'the same bag: it picks up where it stopped.')
    }
    expect(bagStopNext(stop('something new'))).toBe(bagStopNext(stop('card')))
  })

  it.each(['en', 'fr'] as const)('says of a bag of which nothing was unpacked only what is true, in %s', (lang) => {
    i18n.global.locale.value = lang
    const { t } = i18n.global
    const said = (more: object, code = 'closing') => {
      const e = new BagError(code, { path: 'Config/recents.txt', stopped: { files: 0, at: null, mixed: false, resume_aside: false, ...more } })
      return [bagStopTitle(e), ...bagStopLines(e)]
    }
    const [none, partly] = [t('tools.bag.stoppedNoneTitle'), t('tools.bag.stoppedTitle')]
    const [rest, kept, aside] = ['stoppedRest', 'stoppedKept', 'stoppedResume'].map((key) => t(`tools.bag.${key}`))
    const onward = lang === 'fr' ? 'reprend là où' : 'picks up where'
    expect(none).not.toBe(partly)
    for (const code of ['no_room', 'closing', 'unread', 'too_big', 'card', 'list_too_long']) {
      const lines = said({}, code)
      expect(lines, code).toHaveLength(3)
      expect(lines[0], code).toBe(none)
      expect(lines.join(' '), code).not.toMatch(new RegExp(`${onward}|tools\\.|\\{`))
      expect(lines, code).not.toContain(rest)
      expect(lines, code).not.toContain(kept)
    }
    expect(said({ at: zelda, resume_aside: true })).toContain(aside)
    // The first game was begun: the bag is on the card in part, whatever the count says.
    const begun = said({ at: zelda, mixed: true })
    expect([begun[0], begun[1]]).toEqual([partly, t('tools.bag.stoppedMixed')])
    expect(begun[begun.length - 1]).toContain(onward)
    const some = said({ files: 2 })
    expect(some[0]).toBe(partly)
    expect(some).toEqual(expect.arrayContaining([rest, kept]))
    expect(some[some.length - 1]).toContain(onward)
  })

  it.each(['en', 'fr'] as const)('has no file deleted that it does not name, in %s', (lang) => {
    i18n.global.locale.value = lang
    const stop = (code: string, at: typeof zelda | null) => {
      const e = new BagError(code, { stopped: { files: 5, at, mixed: false, resume_aside: false } })
      return [bagStopText(e), bagStopNext(e)]
    }
    expect(stop('too_big', null)).toEqual(stop('card', null))
    expect(stop('too_big', zelda)[0]).toContain('Zelda (GBA)')
    expect(stop('too_big', zelda)[1]).toMatch(/supprimez\u2011le|delete it/)
  })

  it('takes nothing for stored after an error of the card at no save', () => {
    const doubt = (code: string, at: typeof zelda | null, path = '') =>
      bagStopDoubt(new BagError(code, { path, stopped: { files: 5, at, mixed: false, resume_aside: false } }))
    expect([doubt('card', null), doubt('something new', null)]).toEqual([true, true])
    expect([doubt('card', zelda), doubt('no_room', null), doubt('list_too_long', null, 'Config/recents.txt')]).toEqual([false, false, false])
  })

  it('names the list or the file at fault, and the room', () => {
    const said = (code: string, more = {}) => bagErrorText(new BagError(code, more), 'send')
    expect(said('list_too_long', { path: 'Config/favorites.txt' })).toContain('favorites list')
    expect(said('list_too_long', { path: 'Config/finished.txt' })).toContain('finished games list')
    expect(said('list_too_long', { path: 'Config/recents.txt' })).toContain('history')
    expect(said('unread', { path: 'Saves/GBA/Zelda.sav' })).toContain('Saves/GBA/Zelda.sav')
    expect(said('no_room', { need: 48 * 1024 ** 2, free: 0 })).toContain('48 MB needed, 0 B free')
  })

  it('counts in both languages', () => {
    const left = { ...nothing, ignored: 1, hidden_kept: 1, skipped: 2, lists_left: { ...none, recents: 3 } }
    expect(bagLeftOut(left)).toEqual([
      '3 games of the history are left out: the console keeps the last 10.',
      'The hidden games of the card do not change while Kid Mode is on.',
      '1 file in the bag is not recognized and is left out.',
      '2 files were already missing from this bag when it was packed.',
    ])
    i18n.global.locale.value = 'fr'
    const { t } = i18n.global
    expect(bagLeftOut(left)[1]).toBe('Les jeux cachés de la carte ne changent pas tant que le mode enfant est allumé.')
    expect(bagLeftOut(left)[2]).toBe('1 fichier du sac n\'est pas reconnu et est laissé de côté.')
    expect(t('tools.bag.replacedTitle', 1)).toBe('1 sauvegarde sera remplacée')
    expect(t('tools.bag.replacedTitle', 60)).toBe('60 sauvegardes seront remplacées')
    expect([0, 1, 5].map((n) => t('tools.bag.stoppedCount', n))).toEqual([
      'Aucun fichier n\'est rentré.', '1 fichier est déjà rentré.', '5 fichiers sont déjà rentrés.',
    ])
  })

  it('has a name for every count', () => {
    const all = bagCounts({
      ...nothing, saves_new: 1, saves_replaced: [zelda], lists_added: { favorites: 1, finished: 1, recents: 1 }, statuses_added: 1,
      collections_new: 1, collections_merged: 1, collection_games_added: 2, settings_replaced: 1,
    })
    expect(all.map(({ key }) => key)).toEqual(Object.keys(en.tools.bag.count))
    expect(bagCounts(nothing)).toEqual([])
  })

  it('sends to the page of a game only when there is one', () => {
    const snes = { ...zelda, platform: 'SNES' }
    expect(oldSavesText([zelda])).toContain('Saves tab')
    expect(oldSavesText([zelda])).not.toContain('Backups/web')
    expect(oldSavesText([zelda, snes])).toContain('For a Game Boy, Color or Advance game')
    // The console says it could, but the page shows no game of the home consoles.
    expect(oldSavesText([snes])).not.toContain('Saves tab')
    expect(oldSavesText([{ ...zelda, restorable: false }])).toContain('Backups/web')
  })
})

describe('the moving bag on the page', () => {
  const routes = [{ path: '/dashboard/tools', name: 'tools', component: { template: '<i />' } }]
  const open = () => mountPage(MovingBag, routes, '/dashboard/tools')

  it('shows what changes, and unpacks only once asked', async () => {
    const page = await open()
    await page.act('send', bag)
    expect(page.inside().step).toBe('preview')
    expect(calls).toEqual(['POST /api/bag'])
    await page.act('apply')
    expect(page.inside().step).toBe('done')
    page.close()
    expect(calls).toEqual(['POST /api/bag', 'POST /api/bag?apply=a%20b'])
  })

  it('has something to unpack when only play time changes', async () => {
    const shown = async (step: string, changes: BagChanges) => {
      const { title, nothing: none } = (await mountPage(BagDialog, routes, '/dashboard/tools', { step, changes })).inside()
      return [title, none]
    }
    expect(await shown('preview', { ...nothing, played: true })).toEqual([en.tools.bag.previewTitle, false])
    expect(await shown('preview', { ...nothing, played: false })).toEqual([en.tools.bag.nothingTitle, true])
    expect(await shown('preview', { ...nothing, statuses_added: 1 })).toEqual([en.tools.bag.previewTitle, false])
    expect(await shown('preview', { ...nothing, collections_new: 1 })).toEqual([en.tools.bag.previewTitle, false])
    // A console from before says nothing of it.
    expect(await shown('preview', nothing)).toEqual([en.tools.bag.nothingTitle, true])
    expect(await shown('preview', { ...nothing, saves_new: 1 })).toEqual([en.tools.bag.previewTitle, false])
  })

  it('throws the bag away when the user gives up, or leaves', async () => {
    const page = await open()
    await page.act('send', bag)
    await page.act('close')
    expect(page.inside().step).toBe('idle')
    await page.act('send', bag)
    page.close()
    await settled()
    expect(calls.filter((c) => c === 'DELETE /api/bag?id=a%20b')).toHaveLength(2)
  })

  it('throws the bag away when the user leaves while the console checks it', async () => {
    let go = () => {}
    holdCheck = new Promise((r) => { go = r })
    const page = await open()
    const sending = page.act('send', bag)
    await settled()
    expect(page.inside().step).toBe('checking')
    page.close()
    go()
    await sending
    expect(calls).toEqual(['POST /api/bag', 'DELETE /api/bag?id=a%20b'])
  })

  it('leaves the bag to a user who came back and sent it again', async () => {
    let go = () => {}
    holdCheck = new Promise((r) => { go = r })
    const before = await open()
    const sending = before.act('send', bag)
    await settled()
    before.close()
    holdCheck = undefined
    const page = await open()
    await page.act('send', bag)
    go()
    await sending
    expect(page.inside().step).toBe('preview')
    expect(calls).toEqual(['POST /api/bag', 'POST /api/bag'])
    page.close()
  })

  it('starts nothing else behind its dialog, which the keyboard can leave', async () => {
    const page = await open()
    await page.act('send', bag)
    expect(page.inside().busy).toBe(true)
    await page.act('pack')
    await page.act('send', bag)
    expect([page.inside().step, calls]).toEqual(['preview', ['POST /api/bag']])
    await page.act('close')
    expect(page.inside().busy).toBe(false)
    expect(calls).toContain('DELETE /api/bag?id=a%20b')
    page.close()
  })

  it('tells a user who went elsewhere that nothing was unpacked', async () => {
    const page = await open()
    await page.act('send', bag)
    answers.POST = refusal(503, { error: 'x', code: 'stopped', reason: 'closing', files: 0, mixed: false, resume_aside: false, at: null })
    const ends = page.act('apply')
    page.close()
    await ends
    expect(toastState.message).toBe(i18n.global.t('tools.bag.stoppedNoneTitle'))
  })

  it('leaves no refused bag on the card, whose room it would take', async () => {
    const page = await open()
    await page.act('send', bag)
    answers.POST = refusal(507, { error: 'x', code: 'no_room' })
    await page.act('apply')
    expect(page.inside().error).toBe(en.tools.bag.error.full)
    expect(calls[calls.length - 1]).toBe('DELETE /api/bag?id=a%20b')
    page.close()
  })

  it('does one thing at a time', async () => {
    let go = () => {}
    holdSend = new Promise((r) => { go = r })
    const page = await open()
    const first = page.act('send', bag)
    await settled()
    expect(page.inside().busy).toBe(true)
    await page.act('send', bag)
    await page.act('pack')
    expect(calls).toEqual(['POST /api/bag'])
    go()
    await first
    expect(page.inside().step).toBe('preview')
    page.close()
  })

  it('says why it was refused, and where it stopped', async () => {
    const page = await open()
    sent = { status: 400, body: JSON.stringify({ error: 'x', code: 'newer' }) }
    await page.act('send', bag)
    expect([page.inside().step, page.inside().error]).toEqual(['idle', en.tools.bag.error.newer])
    sent = { status: 200, body: JSON.stringify(seen) }
    answers.POST = refusal(500, { error: 'x', code: 'stopped', reason: 'card', files: 1, mixed: false, resume_aside: false, at: zelda })
    await page.act('send', bag)
    expect(page.inside().error).toBe('')
    await page.act('apply')
    expect(page.inside().step).toBe('stopped')
    page.close()
  })

  it('tells the end to a user who went elsewhere', async () => {
    const page = await open()
    await page.act('send', bag)
    const ends = page.act('apply')
    page.close()
    await ends
    expect(toastState.message).toBe(en.tools.bag.doneTitle)
    expect(calls.filter((c) => c.startsWith('DELETE'))).toEqual([])
  })
})
