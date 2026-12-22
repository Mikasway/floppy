import { refusalOf, type Refusal } from '@/api/client'

export type LoginProblem = 'connection' | 'busy' | 'wrong' | 'locked'

/** What to say on the login page: what happened, then what to do. */
export const LOGIN_TEXTS: Record<LoginProblem, { what: string; todo: string }> = {
  connection: { what: 'login.cannotConnect', todo: 'login.ensureRunning' },
  busy: { what: 'login.busy', todo: 'login.tryAgain' },
  wrong: { what: 'login.wrongPin', todo: 'login.checkPin' },
  locked: { what: 'login.locked', todo: 'login.reopen' },
}

/** `kept`: the PIN was kept from last time, so it is out of date, not mistyped. */
export function loginProblem(e: unknown, kept: boolean): LoginProblem | null {
  const refusal = refusalOf(e)
  if (refusal === 'Locked') return 'locked'
  if (refusal) return kept ? null : 'wrong'
  return e instanceof Error && e.message === 'ConnectionError' ? 'connection' : 'busy'
}

/** Where the login page starts when the console refuses the PIN of an open page. */
export function refusedQuery(why: Refusal, path: string): Record<string, string> {
  return why === 'Locked' ? { error: 'locked', redirect: path } : { redirect: path }
}

export function problemInQuery(error: unknown): LoginProblem | null {
  return error === 'connection' || error === 'locked' ? error : null
}
