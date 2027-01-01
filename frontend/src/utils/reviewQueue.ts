import type { ReviewQueueItem } from '../types'

export const RETRY_CARD_GAP = 4

export function shouldEnqueueInSessionRetry(
  card: ReviewQueueItem,
  correct: boolean,
  wrappingUp = false,
): boolean {
  return !correct && !wrappingUp && (card.mode === 'review' || card.mode === 'lesson')
}

export function buildRetryQueueItem(
  missed: ReviewQueueItem,
  reviewLogId: number | null,
): ReviewQueueItem {
  const base: ReviewQueueItem = {
    ...missed,
    mode: 'retry',
    is_ghost: false,
    lesson: null,
    retry_sentence: null,
    retry_for_log_id: reviewLogId,
  }

  if (missed.retry_sentence && missed.retry_sentence.id !== missed.sentence_id) {
    return {
      ...base,
      sentence_id: missed.retry_sentence.id,
      jp_before: missed.retry_sentence.jp_before,
      jp_after: missed.retry_sentence.jp_after,
      answer: missed.retry_sentence.answer,
      alt_answers: [...missed.retry_sentence.alt_answers],
      hint: missed.retry_sentence.hint,
      english: missed.retry_sentence.english,
      nuance_note: missed.retry_sentence.nuance_note,
    }
  }

  return base
}

export function insertRetryCard(
  queue: ReviewQueueItem[],
  currentIndex: number,
  missed: ReviewQueueItem,
  reviewLogId: number | null,
  gap = RETRY_CARD_GAP,
): { queue: ReviewQueueItem[]; inserted: boolean } {
  if (missed.mode !== 'review' && missed.mode !== 'lesson') {
    return { queue, inserted: false }
  }

  const hasPendingRetry = queue.some(
    (item, index) =>
      index > currentIndex && item.mode === 'retry' && item.grammar_id === missed.grammar_id,
  )
  if (hasPendingRetry) {
    return { queue, inserted: false }
  }

  const insertAt = Math.min(queue.length, Math.max(0, currentIndex + 1 + Math.max(1, gap)))
  const nextQueue = [...queue]
  nextQueue.splice(insertAt, 0, buildRetryQueueItem(missed, reviewLogId))
  return { queue: nextQueue, inserted: true }
}

export function removeRetryCardForLog(
  queue: ReviewQueueItem[],
  currentIndex: number,
  reviewLogId: number | null,
  grammarId: number,
): ReviewQueueItem[] {
  let removed = false
  const nextQueue = queue.filter((item, index) => {
    const isMatch =
      index > currentIndex &&
      item.mode === 'retry' &&
      (reviewLogId != null ? item.retry_for_log_id === reviewLogId : item.grammar_id === grammarId)
    if (isMatch) {
      removed = true
      return false
    }
    return true
  })

  return removed ? nextQueue : queue
}
