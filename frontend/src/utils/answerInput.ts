import type { ImeMode } from './romaji'

// Keep placeholders short (28 characters at most) so they fit the answer box on a 360 px screen.
// Longer guidance belongs in the caption below the box.
export const REVIEW_PLACEHOLDER = 'Type the missing grammar'
export const DOJO_PLACEHOLDER = 'Type the conjugated form'

/** One-line caption explaining what the current input mode does with typed text. */
export function getImeHelp(mode: ImeMode): string {
  switch (mode) {
    case 'hiragana':
      return 'Type romaji (neko → ねこ) or kana'
    case 'katakana':
      return 'Type romaji (neko → ネコ) or kana'
    case 'off':
      return 'Use your own Japanese keyboard'
  }
}
