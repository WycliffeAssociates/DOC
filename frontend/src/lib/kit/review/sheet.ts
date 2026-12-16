// The review sheet in the browser: the words of a language, the answers, the progress, and the answers file. The file has exactly the headings and the columns of the review
// sheets (`review-sheets/csv/<lang>.csv`) so the approve script (`ci/approve_labels.py`) reads it unchanged:
//   Looks good  -> `approve?` = yes
//   Change it   -> `approve?` = yes and `corrected text` = the wording
//   Skip / nothing -> both empty
// One row per word of the language, the words printed in documents first and then the words of the pages, each group ordered by where it appears and then by id (as the sheets).

export type Word = { id: string; kind: 'web' | 'document'; english: string; draft: string }
export type Choice = 'good' | 'change' | 'skip'
export type Answer = { choice: Choice; text?: string }
export type Answers = Record<string, Answer>

export const HEADINGS = ['message id', 'where it appears', 'English source', 'machine draft', 'notes for reviewer', 'approve?', 'corrected text'] as const

const WHERE: [string, string][] = [
  ['common_finding_', 'Result page of all three apps: a note about the document'],
  ['doc_resource_type_', 'DOC, resource types step: the name of a kind of resource'],
  ['doc_', 'DOC pages'],
  ['passages_', 'Passages pages'],
  ['stet_', 'STET pages'],
  ['common_', 'All three apps']
]
const DOCUMENT_WHERE = 'Document words (printed in the Word file and the PDF)'

/** Where a word appears, in plain words (the sheets' second column). */
export function whereAppears(word: Pick<Word, 'id' | 'kind'>): string {
  if (word.kind === 'document') return DOCUMENT_WHERE
  return WHERE.find(([prefix]) => word.id.startsWith(prefix))?.[1] ?? DOCUMENT_WHERE
}

/** The words in the order of the sheet: documents first, then pages; each by where it appears, then id. */
export function ordered(words: readonly Word[]): Word[] {
  const rank = (w: Word) => (w.kind === 'document' ? 0 : 1)
  const compare = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0)
  return [...words].sort((a, b) => rank(a) - rank(b) || compare(whereAppears(a), whereAppears(b)) || compare(a.id, b.id))
}

/** The pieces in curly brackets that the program fills in: the top-level names of a message (`{name}`, `{count, plural, ...}` gives `count`). */
export function placeholders(text: string): string[] {
  const names = new Set<string>()
  let depth = 0
  let start = -1
  for (let i = 0; i < text.length; i++) {
    const ch = text[i]
    if (ch === '{') {
      if (depth === 0) start = i + 1
      depth++
    } else if (ch === '}' && depth > 0) {
      depth--
      if (depth === 0 && start >= 0) {
        const name = text.slice(start, i).split(',')[0]?.trim()
        if (name) names.add(name)
      }
    }
  }
  return [...names].sort()
}

/** An answer counts when it says Looks good, or Change it with a wording. Skip and nothing do not. */
export function isAnswered(a: Answer | undefined): boolean {
  return !!a && (a.choice === 'good' || (a.choice === 'change' && (a.text ?? '').trim() !== ''))
}

export function progress(words: readonly Word[], answers: Answers): { done: number; total: number } {
  return { done: words.filter((w) => isAnswered(answers[w.id])).length, total: words.length }
}

/** One csv field, quoted as Python's csv module does (only when it holds a comma, a quote or a line break). */
function field(value: string): string {
  return /[",\r\n]/.test(value) ? `"${value.replace(/"/g, '""')}"` : value
}

/** The answers file: UTF-8 with a byte order mark, the headings of the review sheet, one row per word, lines ending in CRLF as Python's csv module writes them. */
export function toCsv(words: readonly Word[], answers: Answers): string {
  const lines: string[][] = [[...HEADINGS]]
  for (const w of ordered(words)) {
    const a = answers[w.id]
    const note = w.english.includes('{') ? 'Keep every piece in curly brackets exactly as it is.' : ''
    let approve = ''
    let corrected = ''
    if (a && isAnswered(a)) {
      approve = 'yes'
      if (a.choice === 'change') corrected = (a.text ?? '').trim()
    }
    lines.push([w.id, whereAppears(w), w.english, w.draft, note, approve, corrected])
  }
  return '\uFEFF' + lines.map((row) => row.map(field).join(',')).join('\r\n') + '\r\n'
}

// ---------------------------------------------------------------- kept in the browser

const KEY = 'doc.review.answers.v1.'

type Store = Pick<Storage, 'getItem' | 'setItem'> | null | undefined

export function loadAnswers(storage: Store, lang: string): Answers {
  try {
    const raw = storage?.getItem(KEY + lang)
    if (!raw) return {}
    const parsed: unknown = JSON.parse(raw)
    if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) return {}
    const out: Answers = {}
    for (const [id, v] of Object.entries(parsed as Record<string, unknown>)) {
      if (typeof v !== 'object' || v === null) continue
      const { choice, text } = v as { choice?: unknown; text?: unknown }
      if (choice === 'good' || choice === 'change' || choice === 'skip') out[id] = typeof text === 'string' ? { choice, text } : { choice }
    }
    return out
  } catch {
    return {}
  }
}

export function saveAnswers(storage: Store, lang: string, answers: Answers): boolean {
  try {
    storage?.setItem(KEY + lang, JSON.stringify(answers))
    return !!storage
  } catch {
    return false // storage is blocked or full: the answers last until the page closes, and the page says so
  }
}
