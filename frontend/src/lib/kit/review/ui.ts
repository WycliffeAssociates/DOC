// Review mode: the bar, the answer panel and the list of every word. Plain DOM (no framework), one root element, English words from `strings.ts`.
// Everything the reviewer does is kept through `setAnswer` (the browser's own storage); the only thing that leaves the page is the file the reviewer asks for.
import type { Marking } from './dom'
import { directionOf } from '../l10n/messages'
import { s } from './strings'
import { answerState, answerTo, DESCRIBED, fillNumber, isAnswered, isPunctuationOnly, ordered, placeOf, placeholders, pluralNumbers, pluralView, progress, toCsv, visibleChars, whereAppears } from './sheet'
import type { Answer, Answers, Choice, PluralNumbers, Word } from './sheet'

export type ReviewUi = { refresh: () => void }

type Options = {
  document: Document
  lang: string
  words: readonly Word[]
  marking: Marking
  getAnswers: () => Answers
  /** Keeps the answer of one word (one answer, not this tab's whole copy: another tab of the address may have kept others since). False when the browser is not keeping it. */
  setAnswer: (id: string, answer: Answer) => boolean
  /** Removes the saved answers of this language from the browser's storage (and nothing else); the screen is reset by the caller of this function's own `refresh`. */
  clearAnswers: () => void
  /** True when the hint about the answer mode switch was already shown in this browser. */
  hintSeen: () => boolean
  markHintSeen: () => void
  leave: () => void
}

const CSS = `
#doc-review-root{font:14px/1.4 system-ui,sans-serif;color:#1b1b1b}
#doc-review-root *{box-sizing:border-box}
#doc-review-root .rv-bar{position:fixed;inset-inline:0;inset-block-end:0;z-index:2147483000;background:#1f2a44;color:#fff;padding:8px 12px;display:flex;flex-wrap:wrap;gap:8px 14px;align-items:center}
#doc-review-root .rv-bar button{background:#fff;color:#1f2a44;border:0;border-radius:4px;padding:5px 10px;cursor:pointer;font:inherit}
#doc-review-root .rv-bar button[aria-pressed=true]{background:#ffe27a}
#doc-review-root .rv-switch{display:inline-flex;align-items:center;gap:8px;text-align:start}
#doc-review-root .rv-switch::before{content:'';flex:none;inline-size:30px;block-size:16px;border-radius:8px;background:#9aa3b5;box-shadow:inset 0 0 0 1px rgba(0,0,0,.25);background-image:radial-gradient(circle at 8px 8px,#fff 6px,transparent 6.5px);background-repeat:no-repeat}
#doc-review-root .rv-switch[aria-pressed=true]::before{background-color:#2e8b57;background-image:radial-gradient(circle at 22px 8px,#fff 6px,transparent 6.5px)}
#doc-review-root .rv-once{flex-basis:100%;display:flex;flex-wrap:wrap;gap:6px 12px;align-items:center;background:#ffe27a;color:#4a3b00;padding:6px 8px;border-radius:4px;font-size:13px}
#doc-review-root .rv-once span{flex:1 1 280px}
#doc-review-root .rv-confirm{position:fixed;inset:0;z-index:2147483003;background:rgba(0,0,0,.45);display:flex;align-items:center;justify-content:center;padding:12px}
#doc-review-root .rv-confirm-box{background:#fff;color:#1b1b1b;border:2px solid #1f2a44;border-radius:8px;padding:14px 16px;max-width:440px;width:100%;box-shadow:0 4px 18px rgba(0,0,0,.35)}
#doc-review-root .rv-confirm-box h2{margin:0 0 8px;font-size:17px}
#doc-review-root .rv-confirm-box p{margin:0 0 12px}
#doc-review-root .rv-confirm-box .rv-choices button{border:1px solid #1f2a44;background:#fff;border-radius:4px;padding:5px 10px;cursor:pointer;font:inherit}
#doc-review-root .rv-confirm-box .rv-choices button[data-testid=review-clear-confirm]{background:#9b1c1c;border-color:#9b1c1c;color:#fff}
#doc-review-root .rv-title{font-weight:600}
#doc-review-root .rv-intro{flex-basis:100%;opacity:.85;font-size:12px}
#doc-review-root .rv-warn{background:#ffe27a;color:#4a3b00;padding:2px 6px;border-radius:4px}
#doc-review-root .rv-panel{position:fixed;inset-inline-end:12px;inset-block-end:92px;z-index:2147483001;width:min(420px,calc(100vw - 24px));max-height:60vh;overflow:auto;background:#fff;border:2px solid #1f2a44;border-radius:8px;padding:10px;box-shadow:0 4px 18px rgba(0,0,0,.3)}
#doc-review-root .rv-list{position:fixed;inset:0;z-index:2147483002;background:#fff;overflow:auto;padding:12px 16px 80px}
#doc-review-root .rv-card{border:1px solid #c9ced8;border-radius:6px;padding:8px;margin-block:8px;background:#fafbfd}
#doc-review-root .rv-card[data-state=done]{border-color:#2e8b57;background:#f1faf4}
#doc-review-root .rv-card[data-state=skip]{border-color:#999;background:#f3f3f3}
#doc-review-root .rv-id{font:11px ui-monospace,monospace;color:#555}
#doc-review-root .rv-label{font-size:11px;text-transform:uppercase;letter-spacing:.04em;color:#555;margin-block-start:4px}
#doc-review-root .rv-text{white-space:pre-wrap;overflow-wrap:anywhere}
#doc-review-root .rv-form{margin-block:2px}
#doc-review-root .rv-cat{font:11px ui-monospace,monospace;background:#e6e9f0;border-radius:3px;padding:0 4px;color:#333}
#doc-review-root .rv-hint{font-size:12px;color:#555;margin-block-start:2px}
#doc-review-root .rv-raw{font-size:12px;color:#555;margin-block:1px 4px}
#doc-review-root .rv-choices{display:flex;flex-wrap:wrap;gap:6px;margin-block-start:6px}
#doc-review-root .rv-choices button{border:1px solid #1f2a44;background:#fff;border-radius:4px;padding:4px 9px;cursor:pointer;font:inherit}
#doc-review-root .rv-choices button[aria-pressed=true]{background:#1f2a44;color:#fff}
#doc-review-root textarea{width:100%;margin-block-start:6px;font:inherit;min-block-size:3.2em}
#doc-review-root h2,#doc-review-root h3{margin:12px 0 4px}
::highlight(review-todo){background-color:#ffe27a;color:inherit}
::highlight(review-done){background-color:#b9e8c7;color:inherit}
::highlight(review-skip){background-color:#dcdcdc;color:inherit}
[data-review-attr]{outline:2px dashed #d99a00;outline-offset:1px}
`

type H = Record<string, string | boolean | undefined>

function h(doc: Document, tag: string, attrs: H = {}, ...children: (Node | string)[]): HTMLElement {
  const el = doc.createElement(tag)
  for (const [k, v] of Object.entries(attrs)) if (v !== undefined && v !== false) el.setAttribute(k, v === true ? '' : v)
  for (const c of children) el.append(c)
  return el
}

/** The text with each piece in curly brackets in an element of its own that runs left to right (`{count}`, `{language}`, or a whole `{count, plural, ...}` left as written). */
function isolatePieces(doc: Document, text: string): (Node | string)[] {
  const out: (Node | string)[] = []
  let depth = 0
  let from = 0
  for (let i = 0; i < text.length; i++) {
    if (text[i] === '{') {
      if (depth === 0) {
        if (i > from) out.push(text.slice(from, i))
        from = i
      }
      depth++
    } else if (text[i] === '}' && depth > 0) {
      depth--
      if (depth === 0) {
        out.push(h(doc, 'bdi', { dir: 'ltr' }, text.slice(from, i + 1)))
        from = i + 1
      }
    }
  }
  if (from < text.length) out.push(text.slice(from))
  return out
}

/** The label of a plural form: the CLDR category in plain words (the words of `strings.ts`), or the category as written when it is not one of the six. */
function categoryLabel(category: string): string {
  switch (category) {
    case 'zero':
      return s('review_plural_zero')
    case 'one':
      return s('review_plural_one')
    case 'two':
      return s('review_plural_two')
    case 'few':
      return s('review_plural_few')
    case 'many':
      return s('review_plural_many')
    case 'other':
      return s('review_plural_other')
    default:
      return category
  }
}

const numbersMemo = new Map<string, Map<string, PluralNumbers> | null>()
/** The numbers each plural form is used for in a language (`pluralNumbers`), kept per language and per set of exact numbers: the list shows a plural card many times. */
function numbersFor(lang: string, exact: number[]): Map<string, PluralNumbers> | null {
  const key = `${lang}|${exact.join(',')}`
  if (!numbersMemo.has(key)) numbersMemo.set(key, pluralNumbers(lang, exact))
  return numbersMemo.get(key) ?? null
}

export function mountReview(o: Options): ReviewUi {
  const { document: doc, lang, words, marking } = o
  const ownDir = directionOf(lang)
  const style = doc.createElement('style')
  style.textContent = CSS
  doc.head.append(style)
  const root = h(doc, 'div', { id: 'doc-review-root', dir: 'ltr', lang: 'en' })
  doc.body.append(root)

  let pick = true
  let kept = true
  let refreshers: { el: HTMLElement; run: () => void }[] = [] // the cards that are in the page (the panel's and the list's)

  const progressEl = h(doc, 'span', { 'data-testid': 'review-progress' })
  const onPageEl = h(doc, 'span', { 'data-testid': 'review-on-page' })
  const warnEl = h(doc, 'span', { class: 'rv-warn', hidden: true, 'data-testid': 'review-not-kept' }, s('review_not_kept'))
  const pickBtn = h(doc, 'button', { type: 'button', class: 'rv-switch', 'data-testid': 'review-pick', 'aria-pressed': 'true' })
  const nextBtn = h(doc, 'button', { type: 'button', 'data-testid': 'review-next' }, s('review_next'))
  const listBtn = h(doc, 'button', { type: 'button', 'data-testid': 'review-list-open' }, s('review_list_open'))
  const dlBtn = h(doc, 'button', { type: 'button', 'data-testid': 'review-download' }, s('review_download'))
  const clearBtn = h(doc, 'button', { type: 'button', 'data-testid': 'review-clear' }, s('review_clear'))
  const exitBtn = h(doc, 'button', { type: 'button', 'data-testid': 'review-exit' }, s('review_exit'))
  const bar = h(
    doc,
    'div',
    { class: 'rv-bar', role: 'region', 'aria-label': s('review_bar_title', { language: lang }), 'data-testid': 'review-bar' },
    h(doc, 'span', { class: 'rv-title' }, s('review_bar_title', { language: lang })),
    progressEl,
    onPageEl,
    warnEl,
    pickBtn,
    nextBtn,
    listBtn,
    dlBtn,
    clearBtn,
    exitBtn,
    h(doc, 'span', { class: 'rv-intro' }, s('review_bar_intro'), ' ', s('review_download_hint'))
  )
  root.append(bar)
  // The hint about the answer mode switch: shown the first time the bar appears in this browser (the key is not per page and not per language) and not again, whatever the page.
  let hintEl: HTMLElement | null = null
  const dropHint = () => {
    hintEl?.remove()
    hintEl = null
  }
  if (!o.hintSeen()) {
    const close = h(doc, 'button', { type: 'button', 'data-testid': 'review-pick-hint-close' }, s('review_pick_hint_close'))
    close.addEventListener('click', dropHint)
    hintEl = h(doc, 'div', { class: 'rv-once', role: 'note', 'data-testid': 'review-pick-hint' }, h(doc, 'span', {}, s('review_pick_hint')), close)
    bar.append(hintEl)
    o.markHintSeen()
  }

  const panel = h(doc, 'div', { class: 'rv-panel', hidden: true, role: 'dialog', 'aria-label': s('review_draft'), 'data-testid': 'review-panel' })
  root.append(panel)
  let list: HTMLElement | null = null

  /** The answer to a word as it is now: it is stored with the hashes of the word's English and draft, so that it is not read later as an answer to another text. */
  function set(w: Word, choice: Choice, text?: string): void {
    kept = o.setAnswer(w.id, answerTo(w, choice, text))
    refresh()
  }

  function card(index: number, inList: boolean): HTMLElement | null {
    const w = words[index]
    if (!w) return null
    const el = h(doc, 'div', { class: 'rv-card', 'data-testid': `review-card-${w.id}`, 'data-id': w.id })
    // An entry that is only punctuation is shown with its characters in quotes and its spaces visible, so that the reviewer sees what it is.
    const characters = isPunctuationOnly(w.english)
    const plurals: string[] = []
    // A message with a plural is shown as one labelled line per form; English and draft are each shown by their own shape (one may be plural and the other plain).
    // The language's own text runs in the language's direction and the English stays left to right; a piece in curly brackets is isolated left to right so that it is not scrambled or
    // detached from its words in a right-to-left line. The characters of a punctuation-only entry are shown left to right whatever the language.
    const pieces = new Set<string>() // the pieces in curly brackets inside the lines of a plural: the hint says to keep them too
    const show = (label: string, text: string, own: boolean, testid: string) => {
      const dir = own && !characters ? ownDir : 'ltr'
      const attrs: H = { class: 'rv-text', lang: own ? lang : undefined, dir, 'data-testid': testid }
      const view = characters ? null : pluralView(text)
      el.append(h(doc, 'div', { class: 'rv-label' }, label))
      if (!view) {
        el.append(h(doc, 'div', attrs, ...(characters ? [visibleChars(text)] : isolatePieces(doc, text))))
        return
      }
      plurals.push(view.name)
      // which numbers each line is used for, and a real number in the place of the `#`, from the browser's own plural rules for the language of this text (English for the English)
      const rulesLang = own ? lang : 'en'
      const numbers = numbersFor(rulesLang, view.forms.filter((f) => f.exact).map((f) => Number(f.value)))
      for (const f of view.forms) for (const name of placeholders(f.text)) pieces.add(name) // the text of a line has no plural syntax left: what is in curly brackets is a piece to keep
      el.append(
        h(
          doc,
          'div',
          attrs,
          ...view.forms.map((f) => {
            const info = f.exact ? undefined : numbers?.get(f.category)
            const n = f.exact ? Number(f.value) : info?.sample
            const example = n === undefined || Number.isNaN(n) ? f.text : fillNumber(view, f, rulesLang, n)
            const chip = f.exact ? s('review_plural_exact', { value: f.value }) : info ? s('review_plural_used_for', { category: f.category, numbers: info.label }) : categoryLabel(f.category)
            const row = h(doc, 'div', { class: 'rv-form', 'data-form': f.category, dir }, h(doc, 'span', { class: 'rv-cat', dir: 'ltr', lang: 'en' }, chip), ' ', ...isolatePieces(doc, example))
            // the line as it is written (with the `#`) is kept in view under the example, because it is the text the reviewer keeps when changing it
            if (example !== f.text) row.append(h(doc, 'div', { class: 'rv-raw', 'data-testid': `${testid}-raw-${f.category}` }, h(doc, 'span', { dir: 'ltr', lang: 'en' }, s('review_plural_as_written')), ' ', ...isolatePieces(doc, f.text)))
            return row
          })
        )
      )
    }
    el.append(h(doc, 'div', { class: 'rv-id' }, w.id))
    const what = DESCRIBED[w.id]
    if (what) el.append(h(doc, 'div', { class: 'rv-label' }, s('review_what_hint')), h(doc, 'div', { 'data-testid': `review-what-${w.id}` }, s(what)))
    if (inList) el.append(h(doc, 'div', { class: 'rv-label' }, s('review_where_hint')), h(doc, 'div', { 'data-testid': `review-where-${w.id}` }, placeOf(w)))
    show(s('review_english'), w.english, false, `review-english-${w.id}`)
    show(s('review_draft'), w.draft, true, `review-draft-${w.id}`)
    const hint = h(doc, 'div', { class: 'rv-hint', 'data-testid': `review-plural-hint-${w.id}`, hidden: plurals.length === 0 }, plurals.length ? s('review_plural_hint') + (pieces.size ? s('review_plural_hint_pieces', { names: [...pieces].sort().map((n) => `{${n}}`).join(', ') }) : '') : '')
    el.append(hint)
    const good = h(doc, 'button', { type: 'button', 'data-choice': 'good' }, s('review_looks_good'))
    const change = h(doc, 'button', { type: 'button', 'data-choice': 'change' }, s('review_change'))
    const skip = h(doc, 'button', { type: 'button', 'data-choice': 'skip' }, s('review_skip'))
    const box = h(doc, 'textarea', { 'aria-label': s('review_change_label'), lang, dir: ownDir, 'data-testid': `review-text-${w.id}` }) as HTMLTextAreaElement
    const warn = h(doc, 'div', { class: 'rv-warn', hidden: true })
    // the quiet line of an answer that was given for another text of this entry: the answer is not counted, and its wording (if it had one) is in the box to use again
    const moved = h(doc, 'div', { class: 'rv-hint', hidden: true, 'data-testid': `review-changed-${w.id}` })
    el.append(moved, h(doc, 'div', { class: 'rv-choices' }, good, change, skip), box, warn)
    good.addEventListener('click', () => set(w, 'good'))
    skip.addEventListener('click', () => set(w, 'skip'))
    change.addEventListener('click', () => {
      set(w, 'change', box.value)
      box.focus()
    })
    box.addEventListener('input', () => set(w, 'change', box.value))
    const update = () => {
      const stored = o.getAnswers()[w.id]
      const state = answerState(w, stored)
      const a = state === 'current' ? stored : undefined
      // an answer for another text: its wording is kept in view, in the box, and nothing is pressed
      const earlier = state === 'changed' || state === 'unchecked' ? stored : undefined
      const wording = earlier?.choice === 'change' && (earlier.text ?? '').trim() !== '' ? (earlier.text ?? '') : null
      const line = earlier ? s(state === 'changed' ? 'review_changed_since' : 'review_answer_unchecked') + (wording === null ? '' : ` ${s('review_changed_wording')}`) : ''
      moved.hidden = !earlier
      if (moved.textContent !== line) moved.textContent = line
      good.setAttribute('aria-pressed', String(a?.choice === 'good'))
      change.setAttribute('aria-pressed', String(a?.choice === 'change'))
      skip.setAttribute('aria-pressed', String(a?.choice === 'skip'))
      el.setAttribute('data-state', isAnswered(a) ? 'done' : a?.choice === 'skip' ? 'skip' : 'todo')
      box.hidden = a?.choice !== 'change' && wording === null
      if (a?.choice === 'change' && doc.activeElement !== box) box.value = a.text ?? ''
      else if (wording !== null && doc.activeElement !== box) box.value = wording
      else if (state === 'none' && doc.activeElement !== box) box.value = '' // the answers were cleared (in another tab too): a wording of before is not offered again
      const want = placeholders(w.english).join(', ')
      const have = placeholders(box.value).join(', ')
      warn.hidden = !(a?.choice === 'change' && box.value.trim() !== '' && want !== have)
      const warning = s('review_placeholder_warning', { names: want === '' ? '-' : want })
      if (warn.textContent !== warning) warn.textContent = warning
    }
    refreshers.push({ el, run: update })
    update()
    return el
  }

  function open(indexes: number[]): void {
    panel.replaceChildren()
    for (const i of indexes.slice(0, 4)) {
      const c = card(i, false)
      if (c) panel.append(c)
    }
    panel.hidden = panel.childElementCount === 0
  }

  function openList(): void {
    if (list) return
    const shown = ordered(words)
    const closeBtn = h(doc, 'button', { type: 'button', 'data-testid': 'review-list-close' }, s('review_list_close'))
    const dl = h(doc, 'button', { type: 'button', 'data-testid': 'review-list-download' }, s('review_download'))
    const body = h(doc, 'div', {}, h(doc, 'h2', {}, s('review_list_title')), h(doc, 'div', {}, closeBtn, ' ', dl))
    if (shown.length === 0) body.append(h(doc, 'p', {}, s('review_nothing')))
    let group = ''
    for (const w of shown) {
      const g = `${w.kind}|${whereAppears(w)}`
      if (g !== group) {
        group = g
        body.append(h(doc, 'h3', {}, w.kind === 'document' ? s('review_group_document') : `${s('review_group_web')}: ${whereAppears(w)}`))
      }
      const c = card(words.indexOf(w), true)
      if (c) body.append(c)
    }
    list = h(doc, 'div', { class: 'rv-list', role: 'dialog', 'aria-label': s('review_list_title'), 'data-testid': 'review-list' }, body)
    root.append(list)
    closeBtn.addEventListener('click', closeList)
    dl.addEventListener('click', download)
  }

  function closeList(): void {
    if (!list) return
    list.remove()
    list = null
    refresh()
  }

  function download(): void {
    const csv = toCsv(words, o.getAnswers())
    const url = URL.createObjectURL(new Blob([csv], { type: 'text/csv;charset=utf-8' }))
    const a = h(doc, 'a', { href: url, download: `${lang}.csv` })
    root.append(a)
    a.click()
    a.remove()
    setTimeout(() => URL.revokeObjectURL(url), 10_000)
  }

  /** The confirmation before the answers are removed: what is removed, that it cannot be undone, that downloaded files are not changed. Cancel is the button that has the focus. */
  function askClear(): void {
    if (root.querySelector('[data-testid=review-clear-dialog]')) return
    const cancel = h(doc, 'button', { type: 'button', 'data-testid': 'review-clear-cancel' }, s('review_clear_cancel'))
    const confirm = h(doc, 'button', { type: 'button', 'data-testid': 'review-clear-confirm' }, s('review_clear_confirm'))
    const box = h(
      doc,
      'div',
      { class: 'rv-confirm-box', role: 'alertdialog', 'aria-modal': 'true', 'aria-labelledby': 'rv-clear-title', 'aria-describedby': 'rv-clear-body', 'data-testid': 'review-clear-dialog' },
      h(doc, 'h2', { id: 'rv-clear-title' }, s('review_clear_title')),
      h(doc, 'p', { id: 'rv-clear-body', 'data-testid': 'review-clear-body' }, s('review_clear_body')),
      h(doc, 'div', { class: 'rv-choices' }, cancel, confirm)
    )
    const overlay = h(doc, 'div', { class: 'rv-confirm', 'data-testid': 'review-clear-overlay' }, box)
    const close = () => {
      overlay.remove()
      clearBtn.focus()
    }
    overlay.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') close()
    })
    cancel.addEventListener('click', close)
    confirm.addEventListener('click', () => {
      overlay.remove()
      clearAll()
    })
    root.append(overlay)
    cancel.focus()
  }

  /** Removes this language's answers from storage and resets the screen: the progress, the marks, the cards of the panel and of the list (rebuilt when opened again). */
  function clearAll(): void {
    o.clearAnswers()
    closeList()
    panel.replaceChildren()
    panel.hidden = true
    refresh()
    clearBtn.focus()
  }

  function refresh(): void {
    const { done, total } = progress(words, o.getAnswers())
    const put = (el: HTMLElement, text: string) => {
      if (el.textContent !== text) el.textContent = text
    }
    put(progressEl, s('review_progress', { done, total }))
    put(onPageEl, s('review_on_page', { count: marking.indexesOnPage().length }))
    warnEl.hidden = kept
    put(pickBtn, pick ? s('review_pick_on') : s('review_pick_off'))
    pickBtn.setAttribute('aria-pressed', String(pick))
    panel.style.insetBlockEnd = `${bar.offsetHeight + 10}px` // above the bar, whatever height the bar wraps to
    refreshers = refreshers.filter((r) => r.el.isConnected)
    for (const r of refreshers) r.run()
    marking.paint()
  }

  let cursor = -1
  pickBtn.addEventListener('click', () => {
    pick = !pick
    dropHint() // the reviewer found the switch: the hint has done its work
    refresh()
  })
  clearBtn.addEventListener('click', askClear)
  nextBtn.addEventListener('click', () => {
    const on = marking.indexesOnPage()
    if (on.length === 0) return
    cursor = (cursor + 1) % on.length
    const index = on[cursor]
    if (index === undefined) return
    marking.reveal(index)
    open([index])
  })
  listBtn.addEventListener('click', openList)
  dlBtn.addEventListener('click', download)
  exitBtn.addEventListener('click', o.leave)
  // The word is picked on the press, not on the click: a disabled button (the "Next" of a wizard step) gives no click at all, and its words must be answerable too. The click that
  // follows a press that picked a word is swallowed, so the page's own button does not act.
  let swallow = false
  doc.addEventListener(
    'pointerdown',
    (e) => {
      swallow = false
      if (!pick || (e.target instanceof Node && root.contains(e.target)) || e.button !== 0) return
      const hit = marking.at(e.clientX, e.clientY, e.target)
      if (hit.length === 0) return
      swallow = true
      e.preventDefault()
      e.stopPropagation()
      open(hit)
    },
    true
  )
  doc.addEventListener(
    'click',
    (e) => {
      if (!swallow) return
      swallow = false
      e.preventDefault()
      e.stopPropagation()
    },
    true
  )
  return { refresh }
}
