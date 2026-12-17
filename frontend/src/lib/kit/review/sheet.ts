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

/**
 * The place of a web word (a word of the pages) that `whereAppears` names only by area: the message id mapped to the review string that says which page or step shows it, read from the
 * frontend code that uses the id (`frontend/`, `frontend-passages/`, `frontend-stet/`, `frontend-kit/`). Shown on the screen in the list, in place of the area; the answers file keeps the
 * area text in its second column. The words that `whereAppears` already names more closely (`common_finding_*`, `doc_resource_type_*`) are not here.
 */
export const WEB_PLACES: Readonly<Record<string, ReviewId>> = {
  common_back: 'review_place_common_back',
  common_close: 'review_place_common_close',
  common_complete: 'review_place_common_complete',
  common_download: 'review_place_common_download',
  common_download_docx: 'review_place_common_download_docx',
  common_edit: 'review_place_common_edit',
  common_email_address: 'review_place_common_email_address',
  common_email_me_copy: 'review_place_common_email_me_copy',
  common_email_placeholder: 'review_place_common_email_placeholder',
  common_email_will_be_sent: 'review_place_common_email_will_be_sent',
  common_error_failed: 'review_place_common_error_failed',
  common_error_generic: 'review_place_common_error_generic',
  common_error_reference: 'review_place_common_error_reference',
  common_error_title: 'review_place_common_error_title',
  common_failure_busy: 'review_place_common_failure_busy',
  common_failure_email: 'review_place_common_failure_email',
  common_failure_invalid_request: 'review_place_common_failure_invalid_request',
  common_failure_network: 'review_place_common_failure_network',
  common_failure_no_content: 'review_place_common_failure_no_content',
  common_failure_resource_unreadable: 'review_place_common_failure_resource_unreadable',
  common_failure_server: 'review_place_common_failure_server',
  common_failure_timeout: 'review_place_common_failure_timeout',
  common_failure_too_large: 'review_place_common_failure_too_large',
  common_failure_unavailable: 'review_place_common_failure_unavailable',
  common_filter: 'review_place_common_filter',
  common_findings_details_link: 'review_place_common_findings_details_link',
  common_findings_group_document: 'review_place_common_findings_group_document',
  common_findings_group_input: 'review_place_common_findings_group_input',
  common_findings_group_source: 'review_place_common_findings_group_source',
  common_findings_group_text: 'review_place_common_findings_group_text',
  common_findings_in_book: 'review_place_common_findings_in_book',
  common_findings_in_document: 'review_place_common_findings_in_document',
  common_findings_note: 'review_place_common_findings_note',
  common_findings_severity_error: 'review_place_common_findings_severity_error',
  common_findings_severity_info: 'review_place_common_findings_severity_info',
  common_findings_severity_warning: 'review_place_common_findings_severity_warning',
  common_findings_source_fix_hint: 'review_place_common_findings_source_fix_hint',
  common_findings_source_origin: 'review_place_common_findings_source_origin',
  common_findings_technical: 'review_place_common_findings_technical',
  common_fonts_link: 'review_place_common_fonts_link',
  common_gateway: 'review_place_common_gateway',
  common_gateway_languages: 'review_place_common_gateway_languages',
  common_generate_document: 'review_place_common_generate_document',
  common_generate_file: 'review_place_common_generate_file',
  common_heart: 'review_place_common_heart',
  common_heart_languages: 'review_place_common_heart_languages',
  common_interface_language: 'review_place_common_interface_language',
  common_language_english_name: 'review_place_common_language_english_name',
  common_language_name: 'review_place_common_language_name',
  common_loading: 'review_place_common_loading',
  common_missing_fonts_help: 'review_place_common_missing_fonts_help',
  common_missing_fonts_intro: 'review_place_common_missing_fonts_intro',
  common_next: 'review_place_common_next',
  common_notification: 'review_place_common_notification',
  common_patience: 'review_place_common_patience',
  common_released_on: 'review_place_common_released_on',
  common_review: 'review_place_common_review',
  common_search_by_name_or_code: 'review_place_common_search_by_name_or_code',
  common_search_gateway_languages: 'review_place_common_search_gateway_languages',
  common_search_heart_languages: 'review_place_common_search_heart_languages',
  common_sending_request: 'review_place_common_sending_request',
  common_step_of: 'review_place_common_step_of',
  common_submit: 'review_place_common_submit',
  common_system_version: 'review_place_common_system_version',
  common_task_assembling_content: 'review_place_common_task_assembling_content',
  common_task_converting_docx: 'review_place_common_task_converting_docx',
  common_task_converting_epub: 'review_place_common_task_converting_epub',
  common_task_converting_pdf: 'review_place_common_task_converting_pdf',
  common_task_limiting_tw_words: 'review_place_common_task_limiting_tw_words',
  common_task_locating_assets: 'review_place_common_task_locating_assets',
  common_task_parsing_asset_files: 'review_place_common_task_parsing_asset_files',
  common_task_parsing_usfm_tw: 'review_place_common_task_parsing_usfm_tw',
  common_task_provisioning_asset_files: 'review_place_common_task_provisioning_asset_files',
  common_task_provisioning_usfm_tw: 'review_place_common_task_provisioning_usfm_tw',
  common_task_receiving_request: 'review_place_common_task_receiving_request',
  common_task_sending_email: 'review_place_common_task_sending_email',
  common_your_selections: 'review_place_common_your_selections',
  common_your_selections_heading: 'review_place_common_your_selections_heading',
  doc_basket_book: 'review_place_doc_basket_book',
  doc_basket_empty_book: 'review_place_doc_basket_empty_book',
  doc_basket_empty_language: 'review_place_doc_basket_empty_language',
  doc_basket_empty_resource: 'review_place_doc_basket_empty_resource',
  doc_basket_language: 'review_place_doc_basket_language',
  doc_basket_resource: 'review_place_doc_basket_resource',
  doc_books_loading: 'review_place_doc_books_loading',
  doc_download_pdf: 'review_place_doc_download_pdf',
  doc_file_type: 'review_place_doc_file_type',
  doc_hide_optional: 'review_place_doc_hide_optional',
  doc_include_bc_book_intro: 'review_place_doc_include_bc_book_intro',
  doc_include_bc_chapter_commentary: 'review_place_doc_include_bc_chapter_commentary',
  doc_include_tn_book_intro: 'review_place_doc_include_tn_book_intro',
  doc_include_tn_chapter_intro: 'review_place_doc_include_tn_chapter_intro',
  doc_items_hidden: 'review_place_doc_items_hidden',
  doc_layout: 'review_place_doc_layout',
  doc_layout_by_book: 'review_place_doc_layout_by_book',
  doc_layout_by_chapter: 'review_place_doc_layout_by_chapter',
  doc_layout_by_verse_book: 'review_place_doc_layout_by_verse_book',
  doc_layout_by_verse_chapter: 'review_place_doc_layout_by_verse_chapter',
  doc_leave_warning: 'review_place_doc_leave_warning',
  doc_new_testament: 'review_place_doc_new_testament',
  doc_old_testament: 'review_place_doc_old_testament',
  doc_optional_settings: 'review_place_doc_optional_settings',
  doc_patience_larger: 'review_place_doc_patience_larger',
  doc_pick_resources: 'review_place_doc_pick_resources',
  doc_prince_after: 'review_place_doc_prince_after',
  doc_prince_before: 'review_place_doc_prince_before',
  doc_resources_loading: 'review_place_doc_resources_loading',
  doc_resources_none: 'review_place_doc_resources_none',
  doc_save_link_hint: 'review_place_doc_save_link_hint',
  doc_search_nt_books: 'review_place_doc_search_nt_books',
  doc_search_ot_books: 'review_place_doc_search_ot_books',
  doc_select_all: 'review_place_doc_select_all',
  doc_select_books: 'review_place_doc_select_books',
  doc_select_languages: 'review_place_doc_select_languages',
  doc_show_optional: 'review_place_doc_show_optional',
  doc_step_books: 'review_place_doc_step_books',
  doc_step_languages: 'review_place_doc_step_languages',
  doc_step_resource_types: 'review_place_doc_step_resource_types',
  doc_step_resources: 'review_place_doc_step_resources',
  doc_transfer_error: 'review_place_doc_transfer_error',
  doc_transfer_initializing: 'review_place_doc_transfer_initializing',
  doc_transfer_no_language: 'review_place_doc_transfer_no_language',
  doc_transfer_requested_all: 'review_place_doc_transfer_requested_all',
  doc_transfer_requested_book: 'review_place_doc_transfer_requested_book',
  doc_tw_mode_all: 'review_place_doc_tw_mode_all',
  doc_tw_mode_all_help: 'review_place_doc_tw_mode_all_help',
  doc_tw_mode_link: 'review_place_doc_tw_mode_link',
  doc_tw_mode_link_help: 'review_place_doc_tw_mode_link_help',
  doc_tw_mode_title: 'review_place_doc_tw_mode_title',
  doc_tw_mode_used: 'review_place_doc_tw_mode_used',
  doc_tw_mode_used_help: 'review_place_doc_tw_mode_used_help',
  doc_view: 'review_place_doc_view',
  doc_view_html: 'review_place_doc_view_html',
  doc_view_pdf: 'review_place_doc_view_pdf',
  passages_add_nt_rg: 'review_place_passages_add_nt_rg',
  passages_add_ot_rg1: 'review_place_passages_add_ot_rg1',
  passages_add_ot_rg2: 'review_place_passages_add_ot_rg2',
  passages_add_ot_rg3: 'review_place_passages_add_ot_rg3',
  passages_add_ot_rg4: 'review_place_passages_add_ot_rg4',
  passages_add_ot_rg_all: 'review_place_passages_add_ot_rg_all',
  passages_add_passage: 'review_place_passages_add_passage',
  passages_add_passages: 'review_place_passages_add_passages',
  passages_add_stet: 'review_place_passages_add_stet',
  passages_bible_book: 'review_place_passages_bible_book',
  passages_chapter: 'review_place_passages_chapter',
  passages_choose_book: 'review_place_passages_choose_book',
  passages_choose_chapter: 'review_place_passages_choose_chapter',
  passages_items_hidden: 'review_place_passages_items_hidden',
  passages_language: 'review_place_passages_language',
  passages_loading_books: 'review_place_passages_loading_books',
  passages_loading_nt: 'review_place_passages_loading_nt',
  passages_loading_ot_rg: 'review_place_passages_loading_ot_rg',
  passages_no_bible: 'review_place_passages_no_bible',
  passages_other_passages: 'review_place_passages_other_passages',
  passages_passages: 'review_place_passages_passages',
  passages_select_languages: 'review_place_passages_select_languages',
  passages_selections_empty_language: 'review_place_passages_selections_empty_language',
  passages_selections_empty_passage: 'review_place_passages_selections_empty_passage',
  passages_verses: 'review_place_passages_verses',
  passages_verses_example: 'review_place_passages_verses_example',
  stet_failure_source_file: 'review_place_stet_failure_source_file',
  stet_increase_line_spacing: 'review_place_stet_increase_line_spacing',
  stet_no_bible: 'review_place_stet_no_bible',
  stet_optional_settings: 'review_place_stet_optional_settings',
  stet_select_source_language: 'review_place_stet_select_source_language',
  stet_select_target_language: 'review_place_stet_select_target_language',
  stet_selections_empty_source: 'review_place_stet_selections_empty_source',
  stet_selections_empty_target: 'review_place_stet_selections_empty_target',
  stet_source_language: 'review_place_stet_source_language',
  stet_target_language: 'review_place_stet_target_language',
}

/**
 * Web words for which no use could be found in the frontend code, so they keep the area text: the message ids, each with the reason in the report. A web word that has neither a place in
 * `WEB_PLACES` nor an entry here fails `sheet.test.ts`, so a new word is not added without one of the two. Empty today: every web word is used in the code.
 */
export const NO_PLACE_FOUND: readonly string[] = []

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
