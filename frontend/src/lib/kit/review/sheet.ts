// The review sheet in the browser: the words of a language, the answers, the progress, and the answers file. The file has exactly the headings and the columns of the review
// sheets (`review-sheets/csv/<lang>.csv`) so the approve script (`ci/approve_labels.py`) reads it unchanged:
//   Looks good  -> `approve?` = yes
//   Change it   -> `approve?` = yes and `corrected text` = the wording, exactly as the reviewer left it (the spaces at its ends are part of it: a list separator is `, `)
//   Skip / nothing -> both empty
// One row per word of the language, the words printed in documents first and then the words of the pages, each group ordered by where it appears and then by id (as the sheets).
// `notes for reviewer` holds, after the note about curly brackets when the word has one, the specific place of the word (the text the screen shows under "Where it appears") and, for the
// entries in `DESCRIBED`, what the entry is. The approve script finds its columns by their headings and reads that column only to see whether a row answered `no` starts with "better:"
// (an older instruction), and to find `Answered for: English <hash>, draft <hash>`, which a row with an answer carries last in that cell: the script refuses the row when the catalog's
// English or draft no longer has that hash. The other columns, their order and the order of the rows are as before.
//
// An answer belongs to the text it was given for. Each word comes from the server with a short hash of its English and of its draft; the answer keeps both (`en`, `draft`). When the
// word's hashes are no longer the ones of the answer (a deploy changed the English or the draft), or the answer has none (it was stored before they existed), the answer is not given:
// it is not counted, not written to the file, and the card says so. Its wording, if it had one, stays in the box of the card for the reviewer to use again.

import { s } from './strings'
import type { ReviewId } from './strings'

/** `english_hash` and `draft_hash`: the first 8 hex digits of the SHA-256 of each text, as the server sends them (`doc_l10n::source_hash`). */
export type Word = { id: string; kind: 'web' | 'document'; english: string; draft: string; english_hash?: string; draft_hash?: string }
export type Choice = 'good' | 'change' | 'skip'
/** `en` and `draft` say which text the answer was given for (`stampOf` the word at that moment). An answer without them was stored before they existed. */
export type Answer = { choice: Choice; text?: string; en?: string; draft?: string }
export type Answers = Record<string, Answer>

/** What an answer remembers of a word: the server's hash of its English and of its draft, or the text itself when the server sent no hash (an API older than the page). */
export function stampOf(word: Pick<Word, 'english' | 'draft' | 'english_hash' | 'draft_hash'>): { en: string; draft: string } {
  return { en: word.english_hash ?? word.english, draft: word.draft_hash ?? word.draft }
}

/** An answer to a word as it is now. */
export function answerTo(word: Word, choice: Choice, text?: string): Answer {
  return text === undefined ? { choice, ...stampOf(word) } : { choice, text, ...stampOf(word) }
}

/**
 * What became of a stored answer: `current` when it was given for the English and the draft the word has now, `changed` when one of them is another text since, `unchecked` when the
 * answer does not say what it was given for (stored before the hashes existed), `none` when there is no answer.
 */
export function answerState(word: Word, a: Answer | undefined): 'none' | 'current' | 'changed' | 'unchecked' {
  if (!a) return 'none'
  if (a.en === undefined || a.draft === undefined) return 'unchecked'
  const now = stampOf(word)
  return a.en === now.en && a.draft === now.draft ? 'current' : 'changed'
}

/** The answer of a word when it was given for the text the word has now; otherwise nothing: an answer for another text is not an answer to this one. */
export function currentAnswer(word: Word, answers: Answers): Answer | undefined {
  const a = answers[word.id]
  return answerState(word, a) === 'current' ? a : undefined
}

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
 * whitespace must be here (`sheet.test.ts` fails otherwise). The answers file carries each description in its notes column (`reviewerNote`).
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
 * the generic line; the answers file keeps the generic `whereAppears` text in its second column (so the order of the words is unchanged) and carries this specific place in its notes
 * column (`reviewerNote`). A document word that is not here keeps the generic line, and the audit in the report lists it.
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
 * area text in its second column and carries the place in its notes column. The words that `whereAppears` already names more closely (`common_finding_*`, `doc_resource_type_*`) are not here.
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

/** The place of a word as the screen shows it under "Where it appears": the specific place when the code makes one certain (`PLACES`, `WEB_PLACES`), else the area text of `whereAppears`. */
export function placeOf(word: Pick<Word, 'id' | 'kind'>): string {
  const key = PLACES[word.id] ?? WEB_PLACES[word.id]
  return key ? s(key) : whereAppears(word)
}

/** What an entry is, in plain words, for the entries in `DESCRIBED` (the screen's "What it is" line); null for every other word. */
export function describedAs(id: string): string | null {
  const key = DESCRIBED[id]
  return key ? s(key) : null
}

/** What the notes cell of a row holds besides a reviewer's own comment: the note about curly brackets (when the English has them), then the place, then the description, one line of text. */
export const NOTE_SEPARATOR = ' | '
export const NOTE_PLACE = 'Where it appears: '
export const NOTE_WHAT = 'What it is: '
export const NOTE_CURLY = 'Keep every piece in curly brackets exactly as it is.'
/** On a row with an answer, last in the notes cell: the hashes of the text the answer was given for. `ci/approve_labels.py` reads them (`ANSWERED_FOR` there). */
export const NOTE_ANSWERED_FOR = 'Answered for: '

function answeredFor(a: Answer): string {
  const hash = /^[0-9a-f]{8}$/
  return a.en !== undefined && a.draft !== undefined && hash.test(a.en) && hash.test(a.draft) ? `${NOTE_SEPARATOR}${NOTE_ANSWERED_FOR}English ${a.en}, draft ${a.draft}` : ''
}

/**
 * The `notes for reviewer` cell of a word: the note about curly brackets when the English has a piece in curly brackets (as before), then `Where it appears: <the place the screen shows>`,
 * then `What it is: <the description>` for the entries that have one, separated by ` | `. It never starts with "better:", the one thing the approve script looks for in this column.
 */
export function reviewerNote(word: Word): string {
  const parts: string[] = []
  if (word.english.includes('{')) parts.push(NOTE_CURLY)
  parts.push(NOTE_PLACE + placeOf(word))
  const what = describedAs(word.id)
  if (what) parts.push(NOTE_WHAT + what)
  return parts.join(NOTE_SEPARATOR)
}

/** One form of a plural message: the category as written (`one`, `other`, `few`, `many`, `zero`, `two`, or an exact number `=0`) and the whole text with that form's words in place. */
export type PluralForm = { category: string; exact: boolean; value: string; text: string; body: string }
/** A message with one `{name, plural, ...}` at its top level, read into its forms: `before` and `after` are the words around the plural, `body` of a form is the words inside it. */
export type PluralView = { name: string; forms: PluralForm[]; before: string; after: string }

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
    forms.push({ category, exact: category.startsWith('='), value: category.startsWith('=') ? category.slice(1) : '', text: body, body })
    i = j
  }
  if (close < 0 || forms.length === 0) return null
  const before = text.slice(0, open)
  const after = text.slice(close + 1)
  if (/,\s*(plural|select|selectordinal)\s*,/.test(before + after)) return null
  for (const f of forms) if (/,\s*(plural|select|selectordinal)\s*,/.test(f.text)) return null
  return { name, before, after, forms: forms.map((f) => ({ ...f, text: before + f.text + after })) }
}

// ---------------------------------------------------------------- which numbers a plural form is used for

/** The numbers a plural line is used for, in words for the reviewer, and one number that can stand in the place of the `#` in an example. */
export type PluralNumbers = { label: string; sample: number }

const FINE_LIMIT = 1000 // every whole number from 0 to this is asked of the rules one by one
const PROBES = [10_000, 100_000, 999_999, 1_000_000, 1_000_001, 2_000_000, 10_000_000] // bigger numbers asked to find the forms that only large numbers use (French "many": whole millions)
const FRACTIONS = [1.5, 0.5, 2.5, 10.5, 0.1]
const LISTED = 3 // ranges listed before the rest is summed up as "and so on"

/** The plural rules of the browser for a language, or null when the browser does not have them (no `Intl.PluralRules`, or no data for the language: it would answer with its own). */
export function pluralRulesOf(lang: string): Intl.PluralRules | null {
  try {
    if (typeof Intl === 'undefined' || typeof Intl.PluralRules !== 'function') return null
    if (Intl.PluralRules.supportedLocalesOf([lang]).length === 0) return null
    return new Intl.PluralRules(lang)
  } catch {
    return null
  }
}

type Run = { from: number; to: number; open: boolean; fine: boolean }

function numberText(n: number): string {
  try {
    return new Intl.NumberFormat('en').format(n)
  } catch {
    return String(n)
  }
}

/** A number as the language writes it (the `#` of a message is filled with it); English digits when the language is not known to the browser. */
export function numberIn(lang: string, n: number): string {
  try {
    return new Intl.NumberFormat(Intl.NumberFormat.supportedLocalesOf([lang]).length ? lang : 'en').format(n)
  } catch {
    return String(n)
  }
}

/**
 * For each category the language's rules use for the whole numbers, the numbers it is used for and an example number, computed from the browser's own plural rules (`Intl.PluralRules`),
 * not written per language. `exact` are the numbers that have a line of their own (`=0`): they are left out, as the message format does. Every whole number from 0 to 1,000 is asked; bigger
 * numbers are asked at a few places (powers of ten, a million and its neighbours) so that a form that only large numbers use is found and a run of one form that goes on is not cut at
 * 1,000. A form that only numbers with a fraction use says so. Returns null when the browser has no rules for the language: the lines then keep their generic labels.
 */
export function pluralNumbers(lang: string, exact: readonly number[] = []): Map<string, PluralNumbers> | null {
  const rules = pluralRulesOf(lang)
  if (!rules) return null
  const skip = new Set(exact)
  const runs = new Map<string, Run[]>()
  const push = (cat: string, run: Run) => {
    const list = runs.get(cat) ?? []
    list.push(run)
    runs.set(cat, list)
  }
  let current: { cat: string; run: Run } | null = null
  for (let n = 0; n <= FINE_LIMIT; n++) {
    if (skip.has(n)) {
      current = null
      continue
    }
    const cat = rules.select(n)
    if (current && current.cat === cat && current.run.to === n - 1) current.run.to = n
    else {
      const run: Run = { from: n, to: n, open: false, fine: true }
      push(cat, run)
      current = { cat, run }
    }
  }
  // a long run of one form that reaches the end of the exact scan goes on while the bigger numbers answer the same, and stops just before the first that does not (when it is the next whole number)
  const last = current && current.run.to === FINE_LIMIT ? current : null
  let rest = PROBES.filter((p) => !skip.has(p))
  if (last && last.run.to - last.run.from >= 99) {
    let end = last.run.to
    let stopped = false
    for (const p of rest) {
      if (rules.select(p) !== last.cat) {
        if (p === end + 1 || p === end + 2) end = p - 1
        stopped = true
        break
      }
      end = p
    }
    last.run.to = end
    last.run.open = !stopped
    rest = rest.filter((p) => p > end)
  }
  // the bigger numbers that are left: a form other than the catch-all that only they use is listed by the numbers asked
  for (const p of rest) {
    const cat = rules.select(p)
    if (cat !== 'other') push(cat, { from: p, to: p, open: false, fine: false })
  }
  const out = new Map<string, PluralNumbers>()
  for (const [cat, list] of runs) {
    const points = list.filter((r) => !r.fine)
    const entries = [...list.filter((r) => r.fine), ...points.slice(0, 2)]
    const listed = entries.slice(0, LISTED)
    const parts = listed.map((r) => (r.from === r.to ? numberText(r.from) : r.to === r.from + 1 ? `${numberText(r.from)}, ${numberText(r.to)}` : s('review_plural_a_to_b', { from: numberText(r.from), to: numberText(r.to) })))
    const final = listed[listed.length - 1]
    let label: string
    if (cat === 'other') {
      // the catch-all: a run that goes on says so; otherwise the listed numbers are the first of it
      if (final?.open) {
        parts[parts.length - 1] = `${numberText(final.from)} ${s('review_plural_and_every_larger')}`
        label = parts.join(', ')
      } else label = `${parts.join(', ')} ${s('review_plural_and_every_other')}`
    } else label = parts.join(', ') + (entries.length > LISTED || points.length > 0 ? ` ${s('review_plural_and_so_on')}` : '')
    const withNumber = entries.find((r) => r.to >= 1)
    out.set(cat, { label, sample: withNumber ? Math.max(withNumber.from, 1) : (entries[0]?.from ?? 0) })
  }
  // a form that no whole number uses (Russian "other": only numbers with a fraction): said by an example
  for (const f of FRACTIONS) {
    const cat = rules.select(f)
    if (!out.has(cat)) out.set(cat, { label: s('review_plural_fractions', { example: String(f) }), sample: f })
  }
  return out
}

/** The line of a plural form with a real number put in the place of every `#` (the other pieces in curly brackets stay as written). The stored text is not changed. */
export function fillNumber(view: PluralView, form: PluralForm, lang: string, n: number): string {
  return view.before + form.body.replace(/#/g, numberIn(lang, n)) + view.after
}

// ---------------------------------------------------------------- clear, and the hint that is shown once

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

/** An answer counts when it says Looks good, or Change it with a wording (a wording of white space only is none). Skip and nothing do not. */
export function isAnswered(a: Answer | undefined): boolean {
  return !!a && (a.choice === 'good' || (a.choice === 'change' && (a.text ?? '').trim() !== ''))
}

/** How many words have an answer that counts and was given for the text the word has now. */
export function progress(words: readonly Word[], answers: Answers): { done: number; total: number } {
  return { done: words.filter((w) => isAnswered(currentAnswer(w, answers))).length, total: words.length }
}

/** One csv field, quoted as Python's csv module does (only when it holds a comma, a quote or a line break). */
function field(value: string): string {
  return /[",\r\n]/.test(value) ? `"${value.replace(/"/g, '""')}"` : value
}

/**
 * The answers file: UTF-8 with a byte order mark, the headings of the review sheet, one row per word, lines ending in CRLF as Python's csv module writes them. An answer given for
 * another text than the word has now (`currentAnswer`) is not written: its row is as a row with no answer.
 */
export function toCsv(words: readonly Word[], answers: Answers): string {
  const lines: string[][] = [[...HEADINGS]]
  for (const w of ordered(words)) {
    const a = currentAnswer(w, answers)
    let note = reviewerNote(w)
    let approve = ''
    let corrected = ''
    if (a && isAnswered(a)) {
      approve = 'yes'
      if (a.choice === 'change') corrected = a.text ?? '' // not trimmed: the approve script takes the cell as it is
      note += answeredFor(a)
    }
    lines.push([w.id, whereAppears(w), w.english, w.draft, note, approve, corrected])
  }
  return '\uFEFF' + lines.map((row) => row.map(field).join(',')).join('\r\n') + '\r\n'
}

// ---------------------------------------------------------------- kept in the browser, and shared by the tabs of an address

/** The key of a language's answers: `doc.review.answers.v2.<lang>`. Each answer says which text it was given for (`en`, `draft`). */
export const KEY = 'doc.review.answers.v2.'
/**
 * The key the answers had before they said which text they were given for. It is read and not written: an answer found there (and not under `KEY`) is kept without `en` and `draft`,
 * so it is not counted and its card says so (`answerState` gives `unchecked`). `clearAnswers` removes it with the other.
 */
export const OLD_KEY = 'doc.review.answers.v1.'

type Store = Pick<Storage, 'getItem' | 'setItem'> | null | undefined
type TabStore = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'> | null | undefined

/** The answers under one key; `stamped` false leaves out what they say they were given for (the old key: it did not record it). A damaged value gives none. */
function readKey(storage: Store, key: string, stamped: boolean): Answers {
  try {
    const raw = storage?.getItem(key)
    if (!raw) return {}
    const parsed: unknown = JSON.parse(raw)
    if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) return {}
    const out: Answers = {}
    for (const [id, v] of Object.entries(parsed as Record<string, unknown>)) {
      if (typeof v !== 'object' || v === null) continue
      const { choice, text, en, draft } = v as { choice?: unknown; text?: unknown; en?: unknown; draft?: unknown }
      if (choice !== 'good' && choice !== 'change' && choice !== 'skip') continue
      const a: Answer = typeof text === 'string' ? { choice, text } : { choice }
      if (stamped && typeof en === 'string' && typeof draft === 'string') Object.assign(a, { en, draft })
      out[id] = a
    }
    return out
  } catch {
    return {}
  }
}

/** The answers of a language: those under `KEY`, and for an id that has none there, the one under `OLD_KEY` (without `en` and `draft`). */
export function loadAnswers(storage: Store, lang: string): Answers {
  return { ...readKey(storage, OLD_KEY + lang, false), ...readKey(storage, KEY + lang, true) }
}

/** What storage holds under `KEY` at this moment; null when storage cannot be read (there is none, or it is blocked). */
function storedNow(storage: Store, lang: string): Answers | null {
  try {
    if (!storage) return null
    storage.getItem(KEY + lang)
  } catch {
    return null
  }
  return readKey(storage, KEY + lang, true)
}

/** True for the key of a storage event that can change the answers of `lang`: its key, its older key, or no key at all (the whole storage was emptied). */
export function isAnswersKey(key: string | null, lang: string): boolean {
  return key === null || key === KEY + lang || key === OLD_KEY + lang
}

/** The answers of one language as one tab holds them. Several tabs of an address (DOC, Passages and STET are three) share one storage: see `tabAnswers`. */
export type TabAnswers = {
  /** The answers this tab shows. */
  get: () => Answers
  /** Keeps one answer. False when the browser is not keeping it (storage is blocked or full): the answer then lasts until the page closes, and the page says so. */
  set: (id: string, answer: Answer) => boolean
  /** Clear my answers: removes the answers of the language from storage and from this tab. */
  clear: () => void
  /** Another tab changed storage (a `storage` event with this key), or this tab is shown again: the tab takes what storage holds now. True when the key is one of this language's. */
  storageChanged: (key: string | null) => boolean
}

/**
 * The answers of `lang` for one tab, kept so that two tabs do not undo each other. A tab does not write its own copy of the answers: to keep an answer it reads what storage holds
 * at that moment, puts the one answer in, writes that, and shows the result. So an answer another tab kept in the meantime stays, and answers that another tab removed with Clear my
 * answers do not come back from this tab's older copy: Clear wins, and what this tab answers after it is kept. `storageChanged` is for the browser's `storage` event, which tells an
 * open tab that another tab wrote or cleared. `storage` is asked for on each use and gives null when the browser does not let the page reach it.
 */
export function tabAnswers(storage: () => TabStore, lang: string): TabAnswers {
  let mine = loadAnswers(storage(), lang)
  let unsaved: Answers = {} // answers the browser did not keep (storage blocked or full): written with the next answer that it does keep
  return {
    get: () => mine,
    set(id, answer) {
      unsaved = { ...unsaved, [id]: answer }
      const store = storage()
      const stored = storedNow(store, lang)
      if (store && stored !== null) {
        try {
          store.setItem(KEY + lang, JSON.stringify({ ...stored, ...unsaved }))
          unsaved = {}
          mine = loadAnswers(store, lang)
          return true
        } catch {
          /* blocked or full: below */
        }
      }
      mine = { ...mine, [id]: answer }
      return false
    },
    clear() {
      unsaved = {}
      mine = {}
      clearAnswers(storage(), lang)
    },
    storageChanged(key) {
      if (!isAnswersKey(key, lang)) return false
      const store = storage()
      if (storedNow(store, lang) !== null) mine = { ...loadAnswers(store, lang), ...unsaved }
      return true
    }
  }
}

/**
 * Removes the answers of one language (its key and its older key, and no other) from the browser's storage. The answers of other languages, the hint's key and everything else in
 * storage stay. Returns false when storage is blocked or has no such function: the caller still resets the screen.
 */
export function clearAnswers(storage: Pick<Storage, 'removeItem'> | null | undefined, lang: string): boolean {
  try {
    if (!storage) return false
    storage.removeItem(KEY + lang)
    storage.removeItem(OLD_KEY + lang)
    return true
  } catch {
    return false
  }
}

/** The key that remembers the hint of the answer mode switch was shown: one for the browser (not per page, not per language), and not removed by `clearAnswers`. */
export const HINT_KEY = 'doc.review.hint.v1'

/** True when the hint was shown before in this browser (a blocked storage says false: the hint is then shown again). */
export function hintSeen(storage: Pick<Storage, 'getItem'> | null | undefined): boolean {
  try {
    return storage?.getItem(HINT_KEY) === 'seen'
  } catch {
    return false
  }
}

export function markHintSeen(storage: Pick<Storage, 'setItem'> | null | undefined): boolean {
  try {
    storage?.setItem(HINT_KEY, 'seen')
    return !!storage
  } catch {
    return false
  }
}
