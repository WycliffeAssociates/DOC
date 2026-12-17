// Review mode (docs/REVIEW-MODE.md) through the real stack: a review address, the drafts of one language shown to that session only, the marked words, the answer panel, the
// answers kept in the browser, the list of every word, the file the reviewer downloads, and the gate (on by default, refused on the deny list, off with DOC_REVIEW_MODE=off).
//
// One file for both settings of the review switch. The job says which one the stack runs (REVIEW_EXPECT=on|off) and the stack's approval switch stays `required` in both:
//   off  (DOC_REVIEW_MODE=off) review mode does not exist on any host: the API has no review route, a review address changes nothing in the page, no review code is requested;
//   on   (the default settings, nothing set) the address on `localhost` and on `127.0.0.1` opens a review session on DOC's, the Passages and the STET pages; the production host
//        name (doc.bibleineverylanguage.org, named in the Host header, so the request really carries it) is refused with an empty 404 and a name that only looks like it (a longer
//        name, a name that starts with it) is not.
// The words come from the real catalog (the API's own review route); nothing is stubbed. The file the test downloads is written to REVIEW_RESULTS_DIR for the job to feed to
// `ci/approve_labels.py` (a dry run), with the number of rows the test answered.
import { expect, test } from '@playwright/test'
import type { Browser, Page } from '@playwright/test'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

const UI = process.env.UI_BASE ?? 'http://localhost:8001'
const UI_OTHER_HOST = UI.replace('localhost', '127.0.0.1')
const PRODUCTION = 'doc.bibleineverylanguage.org'
const API = process.env.API_BASE ?? 'http://localhost:5005'
const EXPECT = process.env.REVIEW_EXPECT ?? 'on'
const OUT = process.env.REVIEW_RESULTS_DIR ?? '/results/review'
const LANG = 'fr'

type Word = { id: string; kind: 'web' | 'document'; english: string; draft: string }

const FLOW_PATH = process.env.REVIEW_FLOW_PATH ?? '/passages/language'
const ALL_APPS = [
  { name: 'DOC', path: '/languages' },
  { name: 'Passages', path: '/passages/language' },
  { name: 'STET', path: '/stet/source_languages' }
]
// a developer's machine without the whole stack may run one app only (REVIEW_APPS=DOC); CI runs the three
const APPS = ALL_APPS.filter((a) => !process.env.REVIEW_APPS || process.env.REVIEW_APPS.split(',').includes(a.name))

async function words(request: Page['request']): Promise<Word[]> {
  const r = await request.get(`${API}/l10n/review/words/${LANG}`, { headers: { Origin: UI } })
  expect(r.status()).toBe(200)
  return ((await r.json()) as { words: Word[] }).words
}

/** Every request a page makes, and every script it is given. */
function watch(page: Page) {
  const urls: string[] = []
  const scripts: string[] = []
  const posts: { method: string; url: string; body: string }[] = []
  page.on('request', (req) => {
    urls.push(req.url())
    if (req.method() !== 'GET') posts.push({ method: req.method(), url: req.url(), body: req.postData() ?? '' })
  })
  page.on('response', async (res) => {
    if ((res.headers()['content-type'] ?? '').includes('javascript')) scripts.push(await res.text().catch(() => ''))
  })
  return { urls, scripts, posts }
}

/** The words of the list that are shown on the page as a text of their own (outside the review screens), each with the centre of its place, in the order of the page. */
async function visibleWords(page: Page, candidates: Word[]): Promise<{ word: Word; x: number; y: number }[]> {
  const byDraft = new Map<string, Word>()
  for (const w of candidates) if (w.kind === 'web' && !w.draft.includes('{') && w.draft.trim().length >= 3 && !byDraft.has(w.draft.trim())) byDraft.set(w.draft.trim(), w)
  const spots = await page.evaluate((drafts) => {
    const wanted = new Set(drafts)
    const root = document.getElementById('doc-review-root')
    const out: { text: string; x: number; y: number }[] = []
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT)
    for (let n = walker.nextNode(); n; n = walker.nextNode()) {
      const text = (n as Text).data.trim()
      if (root?.contains(n) || !wanted.has(text)) continue
      const el = n.parentElement
      if (!el || getComputedStyle(el).visibility === 'hidden') continue
      const range = document.createRange()
      range.selectNodeContents(n)
      const r = range.getBoundingClientRect()
      if (r.width > 0 && r.height > 0 && r.top >= 0 && r.bottom <= innerHeight - 90 && r.left >= 0 && r.right <= innerWidth) out.push({ text, x: r.left + r.width / 2, y: r.top + r.height / 2 })
    }
    return out
  }, [...byDraft.keys()])
  return spots.flatMap((s) => {
    const word = byDraft.get(s.text)
    return word ? [{ word, x: s.x, y: s.y }] : []
  })
}

/** Press, on the page, the first word (not in `skip`) that is shown as a text there; returns it. */
async function clickAWordOnPage(page: Page, candidates: Word[], skip: Set<string>): Promise<Word> {
  for (const { word, x, y } of await visibleWords(page, candidates)) {
    if (skip.has(word.id)) continue
    await page.mouse.click(x, y)
    if (await page.getByTestId('review-panel').getByTestId(`review-card-${word.id}`).isVisible()) return word
  }
  throw new Error('no drafted word of the language is shown as a text on this page')
}

async function progressOf(page: Page): Promise<number> {
  const text = (await page.getByTestId('review-progress').textContent()) ?? ''
  return Number(/^(\d+) of/.exec(text)?.[1])
}

mkdirSync(join(OUT, 'shots'), { recursive: true })

async function openReview(browser: Browser, base: string, path: string) {
  const context = await browser.newContext({ acceptDownloads: true, viewport: { width: 1200, height: 900 } })
  const page = await context.newPage()
  const seen = watch(page)
  await page.goto(`${base}${path}?review=${LANG}`)
  return { context, page, seen }
}

// Analytics. Each app's page (app.html of frontend, frontend-passages, frontend-stet) loads Google Analytics' tag (G-ZJECQPPTKR) from googletagmanager.com for an ordinary visitor. A review session
// (a tab whose address asks for review, or that is already in one) loads nothing from Google at all: no tag, no call to google-analytics.com, no dataLayer. The calls to Google are answered with an
// abort here (the test is not about the network of the runner): a request is recorded when the page makes it, whatever its answer, so what is asserted is what the page does.
const GOOGLE = /(^|\.)(googletagmanager\.com|google-analytics\.com|analytics\.google\.com)$/
const TAG_SCRIPT = 'https://www.googletagmanager.com/gtag/js?id=G-ZJECQPPTKR'

async function watchGoogle(page: Page): Promise<string[]> {
  const calls: string[] = []
  await page.route((url) => GOOGLE.test(url.hostname), (route) => route.abort())
  page.on('request', (req) => {
    if (GOOGLE.test(new URL(req.url()).hostname)) calls.push(`${req.method()} ${req.url()}`)
  })
  return calls
}

async function dataLayerCommands(page: Page): Promise<string[] | null> {
  return page.evaluate(() => {
    const layer = (window as unknown as { dataLayer?: ArrayLike<ArrayLike<unknown>> }).dataLayer
    return layer === undefined ? null : Array.from(layer, (entry) => String(entry[0]))
  })
}

test.describe('analytics', () => {
  for (const app of APPS) {
    test(`${app.name}: an ordinary visit loads the tag as it always did (the address has no review)`, async ({ browser }) => {
      const context = await browser.newContext()
      const page = await context.newPage()
      const calls = await watchGoogle(page)
      await page.goto(`${UI}${app.path}`)
      await page.waitForLoadState('networkidle')
      expect(calls).toContain(`GET ${TAG_SCRIPT}`)
      expect(await dataLayerCommands(page)).toEqual(['js', 'config'])
      await context.close()
    })
  }

  test.describe('in a review session', () => {
    test.skip(EXPECT !== 'on', 'this stack runs with review mode off')

    for (const app of APPS) {
      test(`${app.name}: nothing is loaded from or sent to Google, also after the tab goes to an address without review`, async ({ browser }) => {
        const context = await browser.newContext()
        const page = await context.newPage()
        const calls = await watchGoogle(page)
        await page.goto(`${UI}${app.path}?review=${LANG}`)
        await expect(page.getByTestId('review-bar')).toBeVisible()
        await page.waitForTimeout(3000) // a review page does not reach network idle; the tag, if it were loaded, is requested within the first moments
        expect(calls).toEqual([])
        expect(await dataLayerCommands(page)).toBeNull()
        // the same tab, the plain address: the tab is still in its review session, so the page still loads nothing from Google
        await page.goto(`${UI}${app.path}`)
        await expect(page.getByTestId('review-bar')).toBeVisible()
        await page.waitForTimeout(3000) // a review page does not reach network idle; the tag, if it were loaded, is requested within the first moments
        expect(calls).toEqual([])
        expect(await dataLayerCommands(page)).toBeNull()
        await context.close()
      })
    }
  })
})

test.describe('review mode is off (DOC_REVIEW_MODE=off)', () => {
  test.skip(EXPECT !== 'off', 'this stack runs with review mode on')

  test('the API has no review route, whatever the host: the answer is the one of any route that does not exist', async ({ request }) => {
    const nothing = await request.get(`${API}/no/such/route`)
    expect(nothing.status()).toBe(404)
    const nothingBody = await nothing.text()
    for (const origin of [UI, UI_OTHER_HOST, 'https://doc-dev.walink.org', `https://${PRODUCTION}.example.net`]) {
      for (const path of ['/l10n/review/status', `/l10n/review/words/${LANG}`]) {
        const r = await request.get(`${API}${path}`, { headers: { Origin: origin } })
        expect(r.status(), `${path} from ${origin}`).toBe(404)
        expect(await r.text(), `${path} from ${origin}`).toBe(nothingBody)
      }
    }
    // the production host is refused by the gateway first: an empty 404 (no body at all), also with the mode off
    for (const path of ['/l10n/review/status', `/l10n/review/words/${LANG}`]) {
      const r = await request.get(`${API}${path}`, { headers: { Origin: `https://${PRODUCTION}` } })
      expect(r.status(), `${path} from production`).toBe(404)
      expect((await r.body()).length, `${path} from production`).toBe(0)
    }
  })

  for (const app of APPS) {
    test(`${app.name}: a review address changes nothing in the page and no review code is sent`, async ({ browser }) => {
      const ordinary = await browser.newContext()
      const reviewing = await browser.newContext()
      const [a, b] = [await ordinary.newPage(), await reviewing.newPage()]
      const seen = watch(b)
      await a.goto(`${UI}${app.path}`)
      await a.waitForLoadState('networkidle')
      await b.goto(`${UI}${app.path}?review=${LANG}`)
      await expect(b.locator('#doc-review-root')).toHaveCount(0)
      await b.waitForLoadState('networkidle')
      // the page is the page: English words, no picker of other languages (the switch is `required`), the same text
      const settled = (t: string) => t.replace(/\.+/g, '.') // the page's own animated "Loading..." has one to three dots at any moment
      expect(settled(await b.locator('body').innerText())).toBe(settled(await a.locator('body').innerText()))
      expect(await b.locator('html').getAttribute('lang')).toBe('en')
      // the only thing a review address costs is one question to the API, answered 404; no draft is asked for and no review code is loaded
      expect(seen.urls.some((u) => u.includes('/l10n/review/words/'))).toBe(false)
      expect(seen.urls.filter((u) => u.includes('/l10n/review/'))).toEqual([`${API}/l10n/review/status`])
      expect(seen.scripts.some((s) => s.includes('doc-review-root'))).toBe(false)
      await ordinary.close()
      await reviewing.close()
    })
  }

  test('an address with no review: no request goes to a review route and the page and its scripts hold no review code', async ({ browser }) => {
    const context = await browser.newContext()
    const page = await context.newPage()
    const seen = watch(page)
    await page.goto(`${UI}/passages/language`)
    await page.waitForLoadState('networkidle')
    expect(seen.urls.filter((u) => u.includes('/l10n/review'))).toEqual([])
    expect(seen.scripts.some((s) => s.includes('doc-review-root'))).toBe(false)
    const html = await (await page.request.get(`${UI}/passages/language`)).text()
    expect(html).not.toContain('doc-review')
    expect(html).not.toContain('l10n/review')
    await context.close()
  })
})

test.describe('review mode is on by default, refused on the production host', () => {
  test.skip(EXPECT !== 'on', 'this stack runs with review mode off')

  test('the gate: with the default settings every host is answered except the production host, which gets the answer of a route that does not exist', async ({ request }) => {
    // changed from "only localhost is answered": the default is now on for every host, refused on the deny list (default doc.bibleineverylanguage.org)
    for (const origin of [UI, UI_OTHER_HOST, 'https://doc-dev.walink.org', `https://${PRODUCTION}.example.net`, `https://${PRODUCTION}.attacker.net:8443`, `https://not-${PRODUCTION}`]) {
      const ok = await request.get(`${API}/l10n/review/status`, { headers: { Origin: origin } })
      expect(ok.status(), origin).toBe(200)
      expect(await ok.json(), origin).toEqual({ review: 'on' })
    }
    const words = await request.get(`${API}/l10n/review/words/${LANG}`, { headers: { Origin: UI } })
    expect(words.status()).toBe(200)
    for (const origin of [`https://${PRODUCTION}`, `https://${PRODUCTION.toUpperCase()}`, `https://${PRODUCTION}:8443`, `https://${PRODUCTION}.`]) {
      for (const path of ['/l10n/review/status', `/l10n/review/words/${LANG}`]) {
        const r = await request.get(`${API}${path}`, { headers: { Origin: origin } })
        expect(r.status(), `${path} from ${origin}`).toBe(404)
        expect((await r.body()).length, `${path} from ${origin}: nothing is sent`).toBe(0)
      }
    }
  })

  test('a request that names the production host in Host is refused at the gateway and at the api, with an empty 404; a look-alike name is not refused', async ({ request }) => {
    // the Host header is the one the gateway forwards to the api as received ($http_host), so this is the request a browser on the production name sends
    const apps = [`/?review=${LANG}`, `/passages/language?review=${LANG}`, `/stet/source_languages?review=${LANG}`]
    for (const host of [PRODUCTION, `${PRODUCTION}:443`, `${PRODUCTION.toUpperCase()}`, `${PRODUCTION}.`]) {
      for (const path of apps) {
        const r = await request.get(`${UI}${path}`, { headers: { Host: host } })
        expect(r.status(), `${path} with Host ${host}`).toBe(404)
        expect((await r.body()).length, `${path} with Host ${host}: nothing is sent`).toBe(0)
      }
      for (const path of ['/l10n/review/status', `/l10n/review/words/${LANG}`]) {
        const r = await request.get(`${API}${path}`, { headers: { Host: host } })
        expect(r.status(), `${path} with Host ${host}`).toBe(404)
        expect((await r.body()).length, `${path} with Host ${host}: nothing is sent`).toBe(0)
      }
    }
    // the production host's ordinary address is not touched
    expect((await request.get(`${UI}/`, { headers: { Host: PRODUCTION } })).status()).not.toBe(404)
    // names that only look like it are not refused (the page is served, the api answers)
    for (const host of [`${PRODUCTION}.example.net`, `${PRODUCTION}.example.net:8001`, `not-${PRODUCTION}`]) {
      for (const path of apps) expect((await request.get(`${UI}${path}`, { headers: { Host: host } })).status(), `${path} with Host ${host}`).not.toBe(404)
      const status = await request.get(`${API}/l10n/review/status`, { headers: { Host: host } })
      expect(status.status(), `status with Host ${host}`).toBe(200)
    }
  })

  test('the approval switch stays `required`: an ordinary visitor of the same site is offered English alone and is served no draft', async ({ request, browser }) => {
    const list = await (await request.get(`${API}/l10n/web/languages`)).json()
    expect(list.approval).toBe('required')
    expect(list.languages).toHaveLength(1)
    const catalog = await (await request.get(`${API}/l10n/web/catalog/${LANG}`)).json()
    expect(catalog.messages).toEqual({})
    // a visitor with the language chosen and no review address still reads English
    const context = await browser.newContext({ locale: 'fr-FR' })
    const page = await context.newPage()
    const seen = watch(page)
    await page.goto(`${UI}/passages/language`)
    await page.waitForLoadState('networkidle')
    await expect(page.locator('#doc-review-root')).toHaveCount(0)
    expect(await page.locator('html').getAttribute('lang')).toBe('en')
    expect(seen.urls.some((u) => u.includes('/l10n/review/'))).toBe(false)
    await context.close()
  })

  test('127.0.0.1, a host the old allow list did not name, opens a review session too (the default is on)', async ({ browser }) => {
    // changed from "a not allowed host: the review address does nothing": the host list no longer decides, the deny list does
    const context = await browser.newContext()
    const page = await context.newPage()
    await page.goto(`${UI_OTHER_HOST}${FLOW_PATH}?review=${LANG}`)
    await expect(page.getByTestId('review-bar')).toBeVisible()
    await expect(page.locator('html')).toHaveAttribute('lang', LANG)
    await context.close()
  })

  for (const app of APPS) {
    test(`${app.name}: a review session shows the drafts, marks the words and opens the panel on a click`, async ({ browser }) => {
      const { context, page } = await openReview(browser, UI, app.path)
      await expect(page.getByTestId('review-bar')).toBeVisible()
      await expect(page.locator('html')).toHaveAttribute('lang', LANG)
      await expect(page.getByTestId('review-progress')).toHaveText(/^0 of 3\d\d words answered$/)
      await expect.poll(async () => Number(/^(\d+) on/.exec((await page.getByTestId('review-on-page').textContent()) ?? '')?.[1])).toBeGreaterThan(0)
      const list = await words(page.request)
      const w = await clickAWordOnPage(page, list, new Set())
      const card = page.getByTestId('review-panel').getByTestId(`review-card-${w.id}`)
      await expect(card).toContainText(w.english)
      await expect(card).toContainText(w.draft)
      await page.screenshot({ path: join(OUT, `shots/${app.name.toLowerCase()}-panel.png`) }).catch(() => undefined)
      await context.close()
    })
  }

  test('the list explains the entries that are only punctuation or a language name, and shows the punctuation as characters', async ({ browser }) => {
    const { context, page } = await openReview(browser, UI, FLOW_PATH)
    await expect(page.getByTestId('review-bar')).toBeVisible()
    const all = await words(page.request)
    const separator = all.find((x) => x.id === 'common_list_separator')
    if (!separator) throw new Error('the language has no common_list_separator')
    expect(separator.english).toBe(', ')
    await page.getByTestId('review-list-open').click()
    const card = page.getByTestId('review-list').getByTestId('review-card-common_list_separator')
    await card.scrollIntoViewIfNeeded()
    await expect(card.getByTestId('review-what-common_list_separator')).toHaveText('Punctuation placed between items in a list.')
    await expect(card.getByTestId('review-english-common_list_separator')).toHaveText('“,␣”')
    await expect(card.getByTestId('review-draft-common_list_separator')).toHaveText(`“${separator.draft.replace(/ /g, '␣')}”`)
    // the place is the specific one the code makes certain; the group heading above it keeps the generic words
    await expect(card).toContainText('Where it appears')
    await expect(card.getByTestId('review-where-common_list_separator')).toContainText('Between the items of a list')
    await expect(page.getByTestId('review-where-doc_page_footer')).toHaveText('Page footer of the Word file and the PDF: the page number.')
    // the two names of the language say what they are; their text is shown as it is written
    await expect(page.getByTestId('review-what-common_language_name')).toHaveText("The language's name written in that language.")
    await expect(page.getByTestId('review-what-common_language_english_name')).toHaveText("The language's name written in English.")
    await expect(page.getByTestId('review-english-common_language_name')).toHaveText('English')
    await page.screenshot({ path: join(OUT, 'shots/list-separator.png') })
    await context.close()
  })

  test('the list names the page or step that shows a web word: one DOC word, one Passages word, one STET word and one word of all three apps', async ({ browser }) => {
    const { context, page } = await openReview(browser, UI, FLOW_PATH)
    await expect(page.getByTestId('review-bar')).toBeVisible()
    const all = await words(page.request)
    // the place is read from the frontend code that uses the word; the words are drafted in French, so the list has them
    const expected: [string, string][] = [
      ['doc_select_languages', 'DOC, step 1 Languages: the page heading.'],
      ['passages_add_passages', 'Passages, step 2 Passages: the page heading.'],
      ['stet_select_source_language', 'STET, step 1 Source language: the page heading.'],
      ['common_back', 'All three apps, every step page: the Back button (the word shows on larger screens).']
    ]
    for (const [id] of expected) if (!all.some((x) => x.id === id && x.kind === 'web')) throw new Error(`the language has no web word ${id}`)
    await page.getByTestId('review-list-open').click()
    for (const [id, place] of expected) {
      const card = page.getByTestId('review-list').getByTestId(`review-card-${id}`)
      await card.scrollIntoViewIfNeeded()
      await expect(card).toContainText('Where it appears')
      // the whole line: no longer only the area ("DOC pages", "Passages pages", "STET pages", "All three apps")
      await expect(card.getByTestId(`review-where-${id}`)).toHaveText(place)
    }
    await page.screenshot({ path: join(OUT, 'shots/list-web-places.png') })
    await context.close()
  })

  test('the list shows a message with a plural as one labelled line per form, each side by its own shape', async ({ browser }) => {
    const { context, page } = await openReview(browser, UI, FLOW_PATH)
    await expect(page.getByTestId('review-bar')).toBeVisible()
    const all = await words(page.request)
    const byId = (id: string) => all.find((x) => x.id === id)
    const loading = byId('passages_loading_books')
    const hidden = byId('doc_items_hidden')
    const passagesHidden = byId('passages_items_hidden')
    if (!loading || !hidden || !passagesHidden) throw new Error('the language lacks a word the test reads')
    expect(loading.english).toContain('=0 {language}')
    expect(hidden.english).toBe('({count}) items hidden')
    expect(hidden.draft).toContain('plural')
    expect(passagesHidden.draft).not.toContain('plural')
    await page.getByTestId('review-list-open').click()
    const list = page.getByTestId('review-list')

    // an exact number is read as "when the number is 0", then one and other; {count} is kept as written
    const card = list.getByTestId('review-card-passages_loading_books')
    await card.scrollIntoViewIfNeeded()
    const english = card.getByTestId('review-english-passages_loading_books')
    await expect(english.locator('.rv-form')).toHaveCount(3)
    await expect(english.locator('.rv-form').nth(0)).toContainText('when the number is 0')
    await expect(english.locator('.rv-form').nth(0)).toContainText('books available for language chosen')
    await expect(english.locator('.rv-form').nth(2)).toContainText('books available for languages chosen')
    await expect(english).not.toContainText('plural')
    await expect(card.getByTestId('review-plural-hint-passages_loading_books')).toBeVisible()
    await expect(card.getByTestId('review-plural-hint-passages_loading_books')).toContainText('{count} stands for a number')

    // English plain, draft plural: only the draft is shown as forms, and the hint is there for it
    const mixed = list.getByTestId('review-card-doc_items_hidden')
    await mixed.scrollIntoViewIfNeeded()
    await expect(mixed.getByTestId('review-english-doc_items_hidden')).toHaveText('({count}) items hidden')
    await expect(mixed.getByTestId('review-english-doc_items_hidden').locator('.rv-form')).toHaveCount(0)
    await expect(mixed.getByTestId('review-draft-doc_items_hidden').locator('.rv-form').first()).toBeVisible()
    await expect(mixed.getByTestId('review-draft-doc_items_hidden')).not.toContainText('plural')
    await expect(mixed.getByTestId('review-plural-hint-doc_items_hidden')).toBeVisible()

    // plain on both sides: no forms, no hint
    const plain = list.getByTestId('review-card-passages_items_hidden')
    await expect(plain.locator('.rv-form')).toHaveCount(0)
    await expect(plain.getByTestId('review-plural-hint-passages_items_hidden')).toBeHidden()
    await page.screenshot({ path: join(OUT, 'shots/list-plural.png') })
    await context.close()
  })

  // Right-to-left sessions (Arabic `arb`, Urdu `ur`): the language's text, its Draft box and its Change it to box run right to left, the English stays left to right, the pieces in curly
  // brackets are kept whole and in order, every plural form the draft uses has its label, and the separator shows its characters.
  for (const rtl of [
    { code: 'arb', categories: ['zero', 'one', 'two', 'few', 'many', 'other'], typed: 'عناصر مخفية' },
    { code: 'ur', categories: ['one', 'other'], typed: 'چھپی ہوئی اشیا' }
  ]) {
    test(`${rtl.code}: the list reads right to left for the draft, left to right for English, with the plural forms, the pieces and the separator intact`, async ({ browser }) => {
      // a tall window: the screenshots of the list are taken at the full width of the window (1200) and show the whole of the few cards that are left on the screen
      const context = await browser.newContext({ acceptDownloads: true, viewport: { width: 1200, height: 1500 } })
      const page = await context.newPage()
      await page.goto(`${UI}${FLOW_PATH}?review=${rtl.code}`)
      await expect(page.getByTestId('review-bar')).toBeVisible()
      const r = await page.request.get(`${API}/l10n/review/words/${rtl.code}`, { headers: { Origin: UI } })
      expect(r.status()).toBe(200)
      const all = ((await r.json()) as { words: Word[] }).words
      const sep = all.find((x) => x.id === 'common_list_separator')
      if (!sep) throw new Error('no separator')
      await page.getByTestId('review-list-open').click()
      const list = page.getByTestId('review-list')
      const dirOf = (loc: ReturnType<Page['locator']>) => loc.evaluate((el) => getComputedStyle(el).direction)

      // the separator: its description, and its characters (the language's own comma and a visible space) left to right
      const sepCard = list.getByTestId('review-card-common_list_separator')
      await sepCard.scrollIntoViewIfNeeded()
      await expect(sepCard.getByTestId('review-what-common_list_separator')).toHaveText('Punctuation placed between items in a list.')
      await expect(sepCard.getByTestId('review-english-common_list_separator')).toHaveText('“,␣”')
      await expect(sepCard.getByTestId('review-draft-common_list_separator')).toHaveText(`“${sep.draft.replace(/ /g, '␣')}”`)
      expect(sep.draft.trim()).toBe('،')

      // the plural: one line per form the draft uses, each with its label, the draft's lines right to left, the labels and the English left to right
      const loading = list.getByTestId('review-card-passages_loading_books')
      await loading.scrollIntoViewIfNeeded()
      const draft = loading.getByTestId('review-draft-passages_loading_books')
      await expect(draft.locator('.rv-form')).toHaveCount(rtl.categories.length)
      for (const [i, c] of rtl.categories.entries()) {
        const row = draft.locator('.rv-form').nth(i)
        await expect(row).toHaveAttribute('data-form', c)
        await expect(row.locator('.rv-cat')).toHaveText(new RegExp(`^${c}: `))
        expect(await dirOf(row)).toBe('rtl')
        expect(await dirOf(row.locator('.rv-cat'))).toBe('ltr')
      }
      expect(await dirOf(draft)).toBe('rtl')
      expect(await dirOf(loading.getByTestId('review-english-passages_loading_books'))).toBe('ltr')
      await expect(loading.getByTestId('review-english-passages_loading_books').locator('.rv-form').first()).toContainText('when the number is 0')

      // common_findings_note (the findings note, "{count, plural, ...}"): one labelled line per form of the language, right to left, the label left to right, English left to right
      const note = list.getByTestId('review-card-common_findings_note')
      await note.scrollIntoViewIfNeeded()
      const noteDraft = note.getByTestId('review-draft-common_findings_note')
      await expect(noteDraft.locator('.rv-form')).toHaveCount(rtl.categories.length)
      for (const [i, c] of rtl.categories.entries()) {
        const row = noteDraft.locator('.rv-form').nth(i)
        await expect(row).toHaveAttribute('data-form', c)
        await expect(row.locator('.rv-cat')).toHaveText(new RegExp(`^${c}: `))
        expect(await dirOf(row)).toBe('rtl')
        expect(await dirOf(row.locator('.rv-cat'))).toBe('ltr')
      }
      expect(await dirOf(noteDraft)).toBe('rtl')
      expect(await dirOf(note.getByTestId('review-english-common_findings_note'))).toBe('ltr')

      // a piece in curly brackets stays whole, left to right, on the left of the words that come before it in the draft
      const hidden = list.getByTestId('review-card-doc_items_hidden')
      await hidden.scrollIntoViewIfNeeded()
      const hiddenDraft = hidden.getByTestId('review-draft-doc_items_hidden')
      expect(await dirOf(hiddenDraft)).toBe('rtl')
      const piece = hiddenDraft.locator('bdi')
      await expect(piece).toHaveText('{count}')
      expect(await dirOf(piece)).toBe('ltr')
      const words0 = await hiddenDraft.evaluate((el) => {
        const text = [...el.childNodes].find((n) => n.nodeType === 3 && (n.textContent ?? '').trim() !== '')
        if (!text) return null
        const range = document.createRange()
        range.selectNodeContents(text)
        const a = range.getBoundingClientRect()
        const b = el.querySelector('bdi')?.getBoundingClientRect()
        return b ? { wordsLeft: a.left, pieceRight: b.right } : null
      })
      if (!words0) throw new Error('no words before the piece')
      expect(words0.pieceRight).toBeLessThanOrEqual(words0.wordsLeft + 1)
      // the round brackets around {count}: the draft is `<words> ({count})`. Seen right to left, the opening bracket stands on the right of the group (between the words and {count}) and
      // the closing one on its left; there is one of each (not doubled), and the piece between them is {count}, left to right
      const brackets = await hiddenDraft.evaluate((el) => {
        const bdi = el.querySelector('bdi')
        const before = bdi?.previousSibling
        const after = bdi?.nextSibling
        if (!bdi || before?.nodeType !== 3 || after?.nodeType !== 3) return null
        const charRect = (node: Text, index: number) => {
          const range = document.createRange()
          range.setStart(node, index)
          range.setEnd(node, index + 1)
          return range.getBoundingClientRect()
        }
        const b = before as Text
        const a = after as Text
        const open = charRect(b, b.data.lastIndexOf('('))
        const close = charRect(a, a.data.indexOf(')'))
        const piece = bdi.getBoundingClientRect()
        const text = el.textContent ?? ''
        return {
          opens: text.split('(').length - 1,
          closes: text.split(')').length - 1,
          openLeft: open.left,
          openRight: open.right,
          closeLeft: close.left,
          closeRight: close.right,
          pieceLeft: piece.left,
          pieceRight: piece.right,
          openIndex: b.data.lastIndexOf('('),
          closeIndex: a.data.indexOf(')')
        }
      })
      if (!brackets) throw new Error('doc_items_hidden: the piece has no text on each side')
      expect(brackets.opens, 'one opening bracket, not doubled').toBe(1)
      expect(brackets.closes, 'one closing bracket, not doubled').toBe(1)
      expect(brackets.openIndex, 'the opening bracket is in the text before the piece').toBeGreaterThanOrEqual(0)
      expect(brackets.closeIndex, 'the closing bracket is in the text after the piece').toBeGreaterThanOrEqual(0)
      expect(brackets.openLeft, 'the opening bracket stands on the right of {count}').toBeGreaterThanOrEqual(brackets.pieceRight - 1)
      expect(brackets.closeRight, 'the closing bracket stands on the left of {count}').toBeLessThanOrEqual(brackets.pieceLeft + 1)
      expect(brackets.openLeft, 'the opening bracket is on the right of the closing one').toBeGreaterThan(brackets.closeRight)
      // two pieces in one line keep their order: {page} is read before {pages}, so it stands to the right of it
      const footer = list.getByTestId('review-draft-doc_page_footer')
      await footer.scrollIntoViewIfNeeded()
      expect(await dirOf(footer)).toBe('rtl')
      await expect(footer.locator('bdi')).toHaveText(['{page}', '{pages}'])
      const [pageBox, pagesBox] = await Promise.all([footer.locator('bdi').nth(0).boundingBox(), footer.locator('bdi').nth(1).boundingBox()])
      if (!pageBox || !pagesBox) throw new Error('no box')
      expect(pageBox.x).toBeGreaterThan(pagesBox.x + pagesBox.width - 1)
      expect(await dirOf(list.getByTestId('review-english-doc_page_footer'))).toBe('ltr')

      // screenshot 1, at the full width of the window: the All words list with only doc_items_hidden, common_findings_note (its plural lines) and common_list_separator left on the screen
      // (the other cards are hidden for the picture only; every assertion above ran with the whole list)
      const shown = ['review-card-doc_items_hidden', 'review-card-common_findings_note', 'review-card-common_list_separator']
      const showOnly = (keep: string[]) =>
        page.evaluate((ids) => {
          for (const card of document.querySelectorAll<HTMLElement>('[data-testid^="review-card-"]')) card.style.display = ids.includes(card.dataset.testid ?? '') ? '' : 'none'
        }, keep)
      await showOnly(shown)
      await expect(list.locator('[data-testid^="review-card-"]:visible')).toHaveCount(3)
      await page.screenshot({ path: join(OUT, `shots/list-rtl-${rtl.code}-items.png`), fullPage: true })

      // the Change it to box runs right to left, the answer is the reviewer's own text, and the card's English stays left to right
      await hidden.getByRole('button', { name: 'Change it to' }).click()
      const box = hidden.getByTestId('review-text-doc_items_hidden')
      expect(await dirOf(box)).toBe('rtl')
      await box.fill(rtl.typed)
      await expect(box).toHaveValue(rtl.typed)
      // the typed text is right-aligned: the same text, in a block of the box's own width, font, padding and direction, ends at the right edge of the box and starts away from its left edge
      const aligned = await box.evaluate((el, text) => {
        const cs = getComputedStyle(el)
        const mirror = document.createElement('div')
        for (const name of ['font', 'letterSpacing', 'wordSpacing', 'lineHeight', 'direction', 'unicodeBidi', 'textAlign', 'boxSizing', 'width', 'paddingLeft', 'paddingRight', 'paddingTop', 'paddingBottom', 'borderLeftWidth', 'borderRightWidth', 'borderStyle'] as const) {
          mirror.style[name] = cs[name]
        }
        mirror.style.position = 'absolute'
        mirror.style.visibility = 'hidden'
        mirror.style.whiteSpace = 'pre-wrap'
        const span = document.createElement('span')
        span.textContent = text
        mirror.appendChild(span)
        el.parentElement?.appendChild(mirror)
        const boxRect = el.getBoundingClientRect()
        const mirrorRect = mirror.getBoundingClientRect()
        const textRect = span.getBoundingClientRect()
        const result = {
          direction: cs.direction,
          textAlign: cs.textAlign,
          rightGap: mirrorRect.right - textRect.right,
          leftGap: textRect.left - mirrorRect.left,
          inset: parseFloat(cs.paddingRight) + parseFloat(cs.borderRightWidth),
          boxWidth: boxRect.width
        }
        mirror.remove()
        return result
      }, rtl.typed)
      expect(aligned.direction).toBe('rtl')
      expect(['start', 'right']).toContain(aligned.textAlign)
      expect(aligned.rightGap, 'the typed text ends at the right edge of the box').toBeLessThanOrEqual(aligned.inset + 2)
      expect(aligned.leftGap, 'and does not start at its left edge').toBeGreaterThan(aligned.rightGap + 10)
      // screenshot 2, full width: the open Change it to box of doc_items_hidden with the typed answer
      await showOnly(['review-card-doc_items_hidden'])
      await page.screenshot({ path: join(OUT, `shots/list-rtl-${rtl.code}-change.png`), fullPage: true })
      await page.screenshot({ path: join(OUT, `shots/list-rtl-${rtl.code}.png`) })
      await context.close()
    })
  }

  test('answers are kept in the browser, survive a reload, fill the list, and are downloaded as the file the approve script reads', async ({ browser }) => {
    const { context, page, seen } = await openReview(browser, UI, FLOW_PATH)
    await expect(page.getByTestId('review-bar')).toBeVisible()
    await expect.poll(async () => Number(/^(\d+) on/.exec((await page.getByTestId('review-on-page').textContent()) ?? '')?.[1])).toBeGreaterThan(1)
    const all = await words(page.request)
    const total = all.length
    expect(total).toBeGreaterThan(300)

    // three words on the page: Looks good, Change it to, Skip
    const used = new Set<string>()
    const good = await clickAWordOnPage(page, all, used)
    used.add(good.id)
    await page.getByTestId('review-panel').getByTestId(`review-card-${good.id}`).getByRole('button', { name: 'Looks good' }).click()
    const changed = await clickAWordOnPage(page, all, used)
    used.add(changed.id)
    const changedCard = page.getByTestId('review-panel').getByTestId(`review-card-${changed.id}`)
    await changedCard.getByRole('button', { name: 'Change it to' }).click()
    await page.getByTestId(`review-text-${changed.id}`).fill('Mon texte corrigé')
    const skipped = await clickAWordOnPage(page, all, used)
    used.add(skipped.id)
    await page.getByTestId('review-panel').getByTestId(`review-card-${skipped.id}`).getByRole('button', { name: 'Skip' }).click()
    expect(await progressOf(page)).toBe(2)
    await page.screenshot({ path: join(OUT, 'shots/passages-answered.png') })

    // a reload: the same address, the answers are still there
    await page.reload()
    await expect(page.getByTestId('review-bar')).toBeVisible()
    await expect(page.getByTestId('review-progress')).toHaveText(`2 of ${total} words answered`)

    // the list holds every word of the language, grouped; the answers show in it; a word of a document (not on any page) is answered there
    await page.getByTestId('review-list-open').click()
    const listEl = page.getByTestId('review-list')
    await expect(listEl.locator('[data-testid^="review-card-"]')).toHaveCount(total)
    await expect(listEl.getByTestId(`review-card-${good.id}`)).toHaveAttribute('data-state', 'done')
    await expect(listEl.getByTestId(`review-card-${changed.id}`)).toHaveAttribute('data-state', 'done')
    await expect(listEl.getByTestId(`review-card-${skipped.id}`)).toHaveAttribute('data-state', 'skip')
    await expect(listEl.getByTestId(`review-text-${changed.id}`)).toHaveValue('Mon texte corrigé')
    const doc = all.find((x) => x.kind === 'document')
    if (!doc) throw new Error('the language has no document word')
    await expect(listEl.locator('h3').first()).toContainText('Words printed in the Word file and the PDF')
    await listEl.getByTestId(`review-card-${doc.id}`).getByRole('button', { name: 'Looks good' }).click()
    await expect(page.getByTestId('review-progress')).toHaveText(`3 of ${total} words answered`)
    await page.screenshot({ path: join(OUT, 'shots/passages-list.png') })

    // download: one file, UTF-8 with a byte order mark, the headings of the review sheet, one row per word
    const [download] = await Promise.all([page.waitForEvent('download'), listEl.getByTestId('review-list-download').click()])
    expect(download.suggestedFilename()).toBe(`${LANG}.csv`)
    const file = join(OUT, `answers/${LANG}.csv`)
    mkdirSync(join(OUT, 'answers'), { recursive: true })
    await download.saveAs(file)
    const bytes = readFileSync(file)
    expect([...bytes.subarray(0, 3)]).toEqual([0xef, 0xbb, 0xbf])
    const text = bytes.toString('utf8').slice(1)
    expect(text.split('\r\n')[0]).toBe('message id,where it appears,English source,machine draft,notes for reviewer,approve?,corrected text')
    expect(text).toContain('Mon texte corrigé')
    writeFileSync(join(OUT, 'answers/expected.txt'), `rows=${total}\napproved=3\n`)

    // nothing of the review was sent anywhere. A review session loads no analytics (see the 'analytics' tests above, which also cover DOC's page); what is asked here is that the platform's own site and API got no write, and that no request of the session, to anyone, carries an answer, a word id or the typed wording.
    expect(seen.posts.filter((r) => r.url.startsWith(UI) || r.url.startsWith(API))).toEqual([])
    const answered = [good.id, changed.id, skipped.id, doc.id, 'Mon texte corrig']
    for (const r of [...seen.posts.map((p) => `${p.url} ${p.body}`), ...seen.urls]) {
      const decoded = decodeURIComponent(r.replace(/\+/g, ' '))
      expect(answered.filter((a) => decoded.includes(a)), r.slice(0, 200)).toEqual([])
    }
    await context.close()
  })
})
