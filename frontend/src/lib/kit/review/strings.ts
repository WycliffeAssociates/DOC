// The words of the review screens (English, ICU like every page word). In the real build these move to a catalog area of the platform (`catalog/web/review/en.json`);
// in the spike they are kept here so that the machine-draft catalog, its counts and its tests do not change (docs/REVIEW-MODE.md, "what was not done").
import { formatMessage } from '../l10n/messages'

export const EN = {
  review_bar_title: 'Review mode: {language}',
  review_bar_intro: 'Check the words that were drafted by a computer. Click a yellow word to answer. Your answers stay in this browser; nothing is sent anywhere.',
  review_progress: '{done} of {total} words answered',
  review_on_page: '{count} on this page',
  review_pick_on: 'Click a word to answer: on',
  review_pick_off: 'Click a word to answer: off',
  review_next: 'Next word on this page',
  review_list_open: 'All words',
  review_list_title: 'All words of this language',
  review_list_close: 'Close',
  review_download: 'Download my answers',
  review_download_hint: 'The file is made in this browser. Send it to the person who asked you to review.',
  review_exit: 'Leave review mode',
  review_english: 'English',
  review_draft: 'Draft',
  review_looks_good: 'Looks good',
  review_change: 'Change it to',
  review_skip: 'Skip',
  review_change_label: 'Your wording',
  review_placeholder_warning: 'Keep every piece in curly brackets exactly as it is: {names}',
  review_group_document: 'Words printed in the Word file and the PDF',
  review_group_web: 'Words on the pages',
  review_nothing: 'There are no drafted words for this language.',
  review_where_hint: 'Where it appears',
  review_not_kept: 'This browser is not keeping your answers. Download them before you leave this page.',
  review_not_on_page: 'This word cannot be shown in place on a page. Answer it here.'
} as const

export type ReviewId = keyof typeof EN

export function s(id: ReviewId, values?: Record<string, string | number>): string {
  return formatMessage(EN[id], 'en', values) ?? id
}
