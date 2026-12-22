/**
 * The page to open once in, from the `redirect` of the address, or null for the home page. The
 * login page itself is not one, whatever comes after its slash: once in, it shows nothing.
 */
export function redirectPath(asked: unknown): string | null {
  if (typeof asked !== 'string' || !asked.startsWith('/')) return null
  const path = asked.split(/[?#]/)[0]!
  return /[^/]/.test(path) ? asked : null
}
