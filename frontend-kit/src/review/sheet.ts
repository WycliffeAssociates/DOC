// The review sheet in the browser: the words of a language, the answers, the progress, and the answers file. The file has exactly the headings and the columns of the review
// sheets (`review-sheets/csv/<lang>.csv`) so the approve script (`ci/approve_labels.py`) reads it unchanged:
//   Looks good  -> `approve?` = yes
//   Change it   -> `approve?` = yes and `corrected text` = the wording
//   Skip / nothing -> both empty
// One row per word of the language, the words printed in documents first and then the words of the pages, each group ordered by where it appears and then by id (as the sheets).

import type { ReviewId } from './strings'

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

/**
 * Entries whose text does not say what they are: the message id mapped to the review string that describes it (`strings.ts`). Every entry whose English text is only punctuation or
 * whitespace must be here (`sheet.test.ts` fails otherwise). The answers file does not carry these descriptions.
 */
export const DESCRIBED: Readonly<Record<string, ReviewId>> = {
  common_list_separator: 'review_describe_common_list_separator',
  common_language_name: 'review_describe_common_language_name',
  common_language_english_name: 'review_describe_common_language_english_name'
}

/** True when the text has no letter and no digit (punctuation, symbols, whitespace, or nothing): a reader cannot tell from it alone what it is for. */
export function isPunctuationOnly(text: string): boolean {
  return !/[\p{L}\p{N}]/u.test(text)
}

/** The text shown between quotes with its spaces made visible (a space as ␣, a no-break space as ⍽, a tab as →, a line break as ↵), so that ", " reads as “,␣”. */
export function visibleChars(text: string): string {
  return `“${text.replace(/ /g, '␣').replace(/\u00a0/g, '⍽').replace(/\t/g, '→').replace(/\r?\n/g, '↵')}”`
}

/**
 * The place of a document word that the code makes certain (where the program prints it): the message id mapped to the review string that says it. Shown on the screen in place of
 * the generic line; the answers file keeps the generic `whereAppears` text in its second column, so the file and the order of the words are unchanged. A document word that is not
 * here keeps the generic line, and the audit in the report lists it.
 */
export const PLACES: Readonly<Record<string, ReviewId>> = {
  common_bridge_note: 'review_place_common_bridge_note',
  common_list_separator: 'review_place_common_list_separator',
  common_no_passage_text: 'review_place_common_no_passage_text',
  common_source_note_general: 'review_place_common_source_note_general',
  common_source_note_no_verse_numbers: 'review_place_common_source_note_no_verse_numbers',
  common_source_note_run_together: 'review_place_common_source_note_run_together',
  common_source_note_unclosed_note: 'review_place_common_source_note_unclosed_note',
  common_source_note_verses_irregular: 'review_place_common_source_note_verses_irregular',
  common_stet_no_verse_text: 'review_place_common_stet_no_verse_text',
  common_tw_link_out: 'review_place_common_tw_link_out',
  common_verse_missing_note: 'review_place_common_verse_missing_note',
  doc_chapter_label: 'review_place_doc_chapter_label',
  doc_generated_on: 'review_place_doc_generated_on',
  doc_page_footer: 'review_place_doc_page_footer',
  doc_testament_both: 'review_place_doc_testament_both',
  doc_testament_new: 'review_place_doc_testament_new',
  doc_testament_old: 'review_place_doc_testament_old',
  doc_title_page_line: 'review_place_doc_title_page_line',
  doc_tw_used_in: 'review_place_doc_tw_used_in',
  doc_tw_used_in_more: 'review_place_doc_tw_used_in_more',
  passages_generated_on: 'review_place_passages_generated_on',
  passages_header_pair: 'review_place_passages_header_pair',
  passages_header_single: 'review_place_passages_header_single',
  passages_title: 'review_place_passages_title',
  doc_resource_name_bc: 'review_place_doc_resource_name_bc',
  doc_resource_name_reg: 'review_place_doc_resource_name_reg',
  doc_resource_name_rg: 'review_place_doc_resource_name_rg',
  doc_resource_name_tn: 'review_place_doc_resource_name_tn',
  doc_resource_name_tn_condensed: 'review_place_doc_resource_name_tn_condensed',
  doc_resource_name_tq: 'review_place_doc_resource_name_tq',
  doc_resource_name_tw: 'review_place_doc_resource_name_tw',
  doc_resource_name_ugnt: 'review_place_doc_resource_name_ugnt',
  doc_resource_name_uhb: 'review_place_doc_resource_name_uhb',
  doc_resource_name_ulb: 'review_place_doc_resource_name_ulb'
}

/** One form of a plural message: the category as written (`one`, `other`, `few`, `many`, `zero`, `two`, or an exact number `=0`) and the whole text with that form's words in place. */
export type PluralForm = { category: string; exact: boolean; value: string; text: string }
/** A message with one `{name, plural, ...}` at its top level, read into its forms. */
export type PluralView = { name: string; forms: PluralForm[] }

/**
 * Reads `... {count, plural, one {...} other {...}} ...` into one line per form, each the whole sentence with that form's words put in the place of the plural (the `#` and every other
 * `{piece}` stay as written). Returns null when the text has no plural, or has a shape not read here (a second plural, `select`, unbalanced brackets): the text is then shown as written.
 */
export function pluralView(text: string): PluralView | null {
  const head = /\{\s*([A-Za-z_]\w*)\s*,\s*plural\s*,/.exec(text)
  if (!head) return null
  const open = head.index
  const name = head[1] ?? ''
  const forms: PluralForm[] = []
  let i = open + head[0].length
  let close = -1
  while (i < text.length) {
    while (i < text.length && /\s/.test(text[i] ?? '')) i++
    if (text[i] === '}') {
      close = i
      break
    }
    const key = /^(=\d+|[a-z]+)\s*\{/.exec(text.slice(i))
    if (!key) return null
    const category = key[1] ?? ''
    let depth = 1
    let j = i + key[0].length
    const bodyStart = j
    while (j < text.length && depth > 0) {
      if (text[j] === '{') depth++
      else if (text[j] === '}') depth--
      j++
    }
    if (depth !== 0) return null
    const body = text.slice(bodyStart, j - 1)
    forms.push({ category, exact: category.startsWith('='), value: category.startsWith('=') ? category.slice(1) : '', text: body })
    i = j
  }
  if (close < 0 || forms.length === 0) return null
  const before = text.slice(0, open)
  const after = text.slice(close + 1)
  if (/,\s*(plural|select|selectordinal)\s*,/.test(before + after)) return null
  for (const f of forms) if (/,\s*(plural|select|selectordinal)\s*,/.test(f.text)) return null
  return { name, forms: forms.map((f) => ({ ...f, text: before + f.text + after })) }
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
