/** The console answered, and said no. The message is its reason, in its own English words, or empty. */
export class ConsoleRefusal extends Error {
  readonly status: number
  constructor(status: number, said = '') {
    super(said)
    this.status = status
  }
}

/** The answer when the console did what was asked, a `ConsoleRefusal` otherwise. */
export async function accepted(res: Response): Promise<Response> {
  if (res.ok) return res
  let said: unknown
  try {
    said = (await res.json()).error
  } catch {
    // No reason the page can read: the refusal stands without one.
  }
  throw new ConsoleRefusal(res.status, typeof said === 'string' ? said : '')
}
