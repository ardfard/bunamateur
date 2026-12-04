/** Turn a standard ichidan/来る potential (…られる) into its casual ら-dropped form (…れる). */
export function raNukiForm(standard: string): string | null {
  if (!standard.endsWith('られる')) return null
  return `${standard.slice(0, -3)}れる`
}

/**
 * True when `input` is the casual ら-dropped form of an ichidan or 来る
 * potential answer (answer_kana / answer_kanji ending in られる → れる).
 * Godan potentials like よめる never end in られる, so they never match.
 * Passives (怒られる) also end in られる but never drop ら — only fire on
 * `targetForm === 'potential'`.
 */
export function isRaNukiOfPotentialAnswer(
  input: string,
  answerKana: string,
  answerKanji: string,
  targetForm: string,
): boolean {
  if (targetForm !== 'potential') return false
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

/**
 * Accepted conjugation dojo answers. 出来る is an older spelling of できる;
 * fold it so する→potential drills still accept it without displaying it.
 */
export function isAcceptedConjugationAnswer(
  input: string,
  answerKana: string,
  answerKanji: string,
): boolean {
  const trimmed = input.trim()
  if (!trimmed) return false
  if (trimmed === answerKana || trimmed === answerKanji) return true
  const folded = trimmed.replaceAll('出来', 'でき')
  return folded === answerKana || folded === answerKanji
}
