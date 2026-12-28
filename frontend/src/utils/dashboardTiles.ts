import { plural } from './plural'

export interface DashboardTileMeta {
  badge: string
  badgeColor: string
  badgePop?: boolean
  sub: string
}

export function getReviewsDueTileMeta(
  reviewsDue: number,
  ghostReviewsDue: number,
  vacationMode: boolean,
): DashboardTileMeta {
  if (reviewsDue <= 0) {
    return {
      badge: 'All clear',
      badgeColor: 'var(--accent-matcha)',
      sub: vacationMode ? 'Paused in Vacation Mode' : 'No reviews waiting right now',
    }
  }

  return {
    badge: `${reviewsDue} due`,
    badgeColor: 'var(--accent-vermilion)',
    sub:
      ghostReviewsDue > 0
        ? `Includes ${plural(ghostReviewsDue, 'ghost')}`
        : 'No ghost reviews due',
  }
}

export function getStudyStreakTileMeta(
  streakDays: number,
  todayReviews: number,
  dailyGoal: number,
  vacationMode: boolean,
): DashboardTileMeta {
  const safeGoal = Math.max(1, dailyGoal)
  const goalMet = todayReviews >= safeGoal

  let sub: string
  if (vacationMode) {
    sub =
      streakDays > 0
        ? 'Streak paused while Vacation Mode is on (resuming can reset it)'
        : 'Vacation Mode active'
  } else if (streakDays > 0 && todayReviews <= 0) {
    sub = 'Study before midnight to keep it'
  } else if (streakDays > 0 && goalMet) {
    sub = 'Daily goal met (resets at midnight)'
  } else if (streakDays > 0) {
    sub = 'Counted for today (resets at midnight)'
  } else {
    sub = 'Start a review today to begin a streak (resets at midnight)'
  }

  return {
    badge: `${todayReviews} / ${safeGoal} today`,
    badgeColor: goalMet ? 'var(--accent-matcha)' : 'var(--accent-amber)',
    badgePop: goalMet,
    sub,
  }
}
