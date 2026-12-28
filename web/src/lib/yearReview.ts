export interface RecordedLaunch {
  platform: string
  title: string
  at: number
}

export function groupLaunches(games: RecordedLaunch[], now: Date) {
  const years = new Map<number, RecordedLaunch[]>()
  const currentYear = now.getUTCFullYear()
  years.set(currentYear, [])
  let omitted = 0

  for (const game of games) {
    const date = new Date(game.at * 1000)
    if (!Number.isFinite(date.getTime()) || date > now) {
      omitted++
      continue
    }
    const year = date.getUTCFullYear()
    const launches = years.get(year) ?? []
    launches.push(game)
    years.set(year, launches)
  }
  for (const launches of years.values()) {
    launches.sort((a, b) => b.at - a.at)
  }
  return { years, omitted }
}
