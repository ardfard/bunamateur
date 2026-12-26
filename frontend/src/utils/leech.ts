export function formatDashboardLeechSub(leechCount: number): string {
  if (leechCount <= 0) return 'Zero leeches — solid retention!'
  if (leechCount === 1) return '1 leech flagged for extra drill'
  return `${leechCount} leeches flagged for extra drill`
}

export function formatTopLeechesBadge(shownCount: number, totalLeechCount?: number): string | null {
  if (shownCount <= 0) return null
  const effectiveTotal =
    totalLeechCount !== undefined ? Math.max(totalLeechCount, shownCount) : shownCount
  if (effectiveTotal > shownCount) {
    return `Top ${shownCount} of ${effectiveTotal}`
  }
  return `${shownCount} flagged`
}
