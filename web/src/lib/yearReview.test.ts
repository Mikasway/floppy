import { describe, expect, it } from 'vitest'
import { groupLaunches } from './yearReview'

const now = new Date('2026-03-01T12:00:00Z')
const launch = (at: string) => ({ platform: 'PlayStation', title: 'Example', at: Date.parse(at) / 1000 })

describe('year review', () => {
  it('keeps the current year selectable when it has no launches', () => {
    const previous = launch('2025-12-31T23:59:59Z')
    const { years } = groupLaunches([previous], now)
    expect(years.get(2026)).toEqual([])
    expect(years.get(2025)).toEqual([previous])
  })

  it('omits launches in the future, including later in the current year', () => {
    const current = launch('2026-01-01T00:00:00Z')
    const { years, omitted } = groupLaunches([current, launch('2026-03-02'), launch('2027-01-01')], now)
    expect(years.get(2026)).toEqual([current])
    expect(years.has(2027)).toBe(false)
    expect(omitted).toBe(2)
  })
})
