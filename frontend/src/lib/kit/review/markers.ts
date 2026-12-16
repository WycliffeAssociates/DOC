// Review mode (a spike, docs/REVIEW-MODE.md): how a machine-drafted word is marked while the page is built, and found again in the page.
//
// A drafted message is served to a review session as `START index MID source END` (three invisible characters and the index of the word in the review list), so every
// string the page builds from it carries the mark with it, whatever the component does with the string: a text, a placeholder, a title, an aria-label. The page marker
// (`dom.ts`) reads the marks, removes them and remembers where each word is. Nothing here touches a page: pure functions.

export const START = '\u2063'
export const MID = '\u2064'
export const END = '\u2062'

/** The source of a message with its mark. The mark sits outside the ICU syntax of the source, so the message formats exactly as it did. */
export function mark(index: number, source: string): string {
  return `${START}${index}${MID}${source}${END}`
}

/** A mark found in a text: the word's index and the span it covers in the text without marks. Marks may nest (a marked word used as the value of another). */
export type Span = { index: number; start: number; end: number }

export type Parsed = { plain: string; spans: Span[] }

export function hasMark(text: string): boolean {
  return text.includes(START) || text.includes(END)
}

/** The text without marks, and where each marked word is in it. A text with no mark is returned as it is. Broken marks (a start with no end) are dropped, the text kept. */
export function parse(text: string): Parsed {
  if (!hasMark(text)) return { plain: text, spans: [] }
  let plain = ''
  const spans: Span[] = []
  const open: { index: number; start: number }[] = []
  let i = 0
  while (i < text.length) {
    const ch = text[i]
    if (ch === START) {
      const mid = text.indexOf(MID, i + 1)
      const digits = mid === -1 ? '' : text.slice(i + 1, mid)
      if (mid !== -1 && /^\d+$/.test(digits)) {
        open.push({ index: Number(digits), start: plain.length })
        i = mid + 1
        continue
      }
      i += 1
      continue
    }
    if (ch === END) {
      const o = open.pop()
      if (o) spans.push({ index: o.index, start: o.start, end: plain.length })
      i += 1
      continue
    }
    if (ch === MID) {
      i += 1
      continue
    }
    plain += ch
    i += 1
  }
  spans.sort((a, b) => a.start - b.start || b.end - a.end)
  return { plain, spans }
}
