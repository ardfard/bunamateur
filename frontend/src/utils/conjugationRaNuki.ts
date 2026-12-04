/** Turn a standard ichidan/来る potential (…られる) into its casual ら-dropped form (…れる). */
export function raNukiForm(standard: string): string | null {
  if (!standard.endsWith('られる')) return null
  return `${standard.slice(0, -3)}れる`
}

/**
 * True when `input` is the casual ら-dropped form of an ichidan or 来る
 * potential answer (answer_kana / answer_kanji ending in られる → れる).
 * Godan potentials like よめる never end in られる, so they never match.
 */
export function isRaNukiOfPotentialAnswer(
  input: string,
  answerKana: string,
  answerKanji: string,
): boolean {
  const trimmed = input.trim()
  if (!trimmed) return false
  for (const answer of [answerKana, answerKanji]) {
    const dropped = raNukiForm(answer)
    if (dropped && trimmed === dropped) return true
  }
  return false
}

export function raNukiNote(answerKana: string, answerKanji: string): string {
  const standard = answerKanji || answerKana
  return `That's the casual ら-dropped form; the standard form is ${standard}.`
}
