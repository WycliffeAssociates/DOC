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

type Word = { id: string; kind: 'web' | 'document'; english: string; draft: string; english_hash?: string; draft_hash?: string }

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
    // above the bar, whatever height it has (the first time it also shows the hint about the answer mode switch)
    const barTop = document.querySelector('[data-testid="review-bar"]')?.getBoundingClientRect().top ?? innerHeight - 90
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
      if (r.width > 0 && r.height > 0 && r.top >= 0 && r.bottom <= barTop - 4 && r.left >= 0 && r.right <= innerWidth) out.push({ text, x: r.left + r.width / 2, y: r.top + r.height / 2 })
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

/** A small reader of the csv the file holds (quotes, doubled quotes, line breaks inside a field), to read the downloaded file back without the writer's help. */
function parseCsv(text: string): string[][] {
  const rows: string[][] = []
  let row: string[] = []
  let cur = ''
  let quoted = false
  for (let i = 0; i < text.length; i++) {
    const ch = text[i]
    if (quoted) {
      if (ch === '"' && text[i + 1] === '"') (cur += '"'), i++
      else if (ch === '"') quoted = false
      else cur += ch
    } else if (ch === '"') quoted = true
    else if (ch === ',') (row.push(cur), (cur = ''))
    else if (ch === '\r' && text[i + 1] === '\n') (row.push(cur), rows.push(row), (row = []), (cur = ''), i++)
    else cur += ch
  }
  return rows
}

/** Presses the bar's Download button and reads the file it gives: the rows after the headings. */
async function downloadedRows(page: Page): Promise<string[][]> {
  const [download] = await Promise.all([page.waitForEvent('download'), page.getByTestId('review-download').click()])
  expect(download.suggestedFilename()).toBe(`${LANG}.csv`)
  const file = join(OUT, 'answers', `download-${Date.now()}-${Math.random().toString(36).slice(2)}.csv`)
  mkdirSync(join(OUT, 'answers'), { recursive: true })
  await download.saveAs(file)
  const text = readFileSync(file).toString('utf8').slice(1)
  const rows = parseCsv(text)
  expect(rows[0]).toEqual(['message id', 'where it appears', 'English source', 'machine draft', 'notes for reviewer', 'approve?', 'corrected text'])
  return rows.slice(1)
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
    // changed from '{count} stands for a number': the lines show the raw ICU `#`, so the hint now says that `#` stands for the number and must be kept as it is
    await expect(card.getByTestId('review-plural-hint-passages_loading_books')).toContainText('In your text, # stands for the number: keep it as it is.')
    await expect(card.getByTestId('review-plural-hint-passages_loading_books')).not.toContainText('curly brackets') // this message has no other piece in curly brackets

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
        await expect(row.locator('.rv-cat')).toHaveText(new RegExp(`^${c}: used for \\S`))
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

      // the plural dialog of common_findings_note on its own (which numbers each line is used for, the example line, the line as written), one screenshot at the full width
      await showOnly(['review-card-common_findings_note'])
      const examples = await noteDraft.locator('.rv-form').evaluateAll((rows) => rows.map((r) => r.textContent ?? ''))
      expect(examples).toHaveLength(rtl.categories.length)
      for (const line of examples) expect(line).toMatch(/used for /)
      await expect(note.getByTestId('review-plural-hint-common_findings_note')).toContainText('# stands for the number')
      expect(await dirOf(note.getByTestId('review-plural-hint-common_findings_note'))).toBe('ltr')
      await page.screenshot({ path: join(OUT, `shots/list-rtl-${rtl.code}-plural.png`), fullPage: true })

      // the new controls of the bar, in a page that runs right to left: the answer mode switch with its words, the hint (first visit), Clear my answers and its confirmation. The review
      // screens are English and stay left to right inside a right-to-left page; nothing is cut off, and the two buttons of the confirmation keep their order
      await list.getByTestId('review-list-close').click()
      expect(await page.evaluate(() => getComputedStyle(document.documentElement).direction)).toBe('rtl')
      const inside = async (loc: ReturnType<Page['locator']>) => {
        const box = await loc.boundingBox()
        if (!box) throw new Error('no box')
        const view = page.viewportSize()
        expect(box.x, 'not cut off on the left').toBeGreaterThanOrEqual(0)
        expect(box.x + box.width, 'not cut off on the right').toBeLessThanOrEqual((view?.width ?? 0) + 0.5)
        return box
      }
      const pick = page.getByTestId('review-pick')
      await expect(pick).toHaveText("Answer mode: on. Turn off to use the page's own buttons")
      expect(await dirOf(pick)).toBe('ltr')
      await inside(pick)
      const hintEl = page.getByTestId('review-pick-hint')
      await expect(hintEl).toBeVisible()
      expect(await dirOf(hintEl)).toBe('ltr')
      await inside(hintEl)
      await page.screenshot({ path: join(OUT, `shots/list-rtl-${rtl.code}-hint.png`) })
      const clear = page.getByTestId('review-clear')
      await expect(clear).toHaveText('Clear my answers')
      expect(await dirOf(clear)).toBe('ltr')
      await inside(clear)
      await clear.click()
      const dialog = page.getByTestId('review-clear-dialog')
      await expect(dialog).toBeVisible()
      expect(await dirOf(dialog)).toBe('ltr')
      await inside(dialog)
      const [keep, wipe] = await Promise.all([inside(page.getByTestId('review-clear-cancel')), inside(page.getByTestId('review-clear-confirm'))])
      expect(keep.x + keep.width, 'Cancel stands on the left of the confirming button, as in English').toBeLessThanOrEqual(wipe.x)
      await expect(dialog).toContainText('cannot be undone')
      await page.screenshot({ path: join(OUT, `shots/list-rtl-${rtl.code}-clear.png`) })
      await page.getByTestId('review-clear-cancel').click()
      await expect(dialog).toHaveCount(0)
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

  // ---- the answers file carries the place and the description (docs/REVIEW-MODE.md, "What the file holds")
  test('the downloaded file has the specific place of a word and the description of the entries that need one, in the notes column, and the other columns as before', async ({ browser }) => {
    const { context, page } = await openReview(browser, UI, FLOW_PATH)
    await expect(page.getByTestId('review-bar')).toBeVisible()
    const all = await words(page.request)
    const rows = await downloadedRows(page)
    expect(rows).toHaveLength(all.length)
    expect(rows.every((r) => r.length === 7)).toBe(true)
    const by = (id: string): string[] => rows.find((r) => r[0] === id) ?? []
    // a document word: its place, the generic area text still in the second column
    expect(by('doc_page_footer')[1]).toBe('Document words (printed in the Word file and the PDF)')
    expect(by('doc_page_footer')[4]).toContain('Where it appears: Page footer of the Word file and the PDF: the page number.')
    // a described entry: the place, then what it is
    expect(by('common_list_separator')[4]).toContain('Where it appears: Between the items of a list')
    expect(by('common_list_separator')[4]).toContain('What it is: Punctuation placed between items in a list.')
    expect(by('common_language_name')[4]).toContain("What it is: The language's name written in that language.")
    expect(by('common_language_english_name')[4]).toContain("What it is: The language's name written in English.")
    // a web word: the page or step, the area still in the second column
    expect(by('doc_select_languages')[1]).toBe('DOC pages')
    expect(by('doc_select_languages')[4]).toBe('Where it appears: DOC, step 1 Languages: the page heading.')
    // the note about curly brackets comes first, as before
    expect(by('doc_page_footer')[4].startsWith('Keep every piece in curly brackets exactly as it is. | Where it appears: ')).toBe(true)
    // every row has a place; none starts with the one thing the approve script looks for ("better:"); the answers columns are empty (nothing answered yet)
    for (const r of rows) {
      expect(r[4], r[0]).toContain('Where it appears: ')
      expect(r[4].toLowerCase().startsWith('better:'), r[0]).toBe(false)
      expect([r[5], r[6]], r[0]).toEqual(['', ''])
    }
    await context.close()
  })

  // ---- answers are kept, Clear my answers (docs/REVIEW-MODE.md, "Starting over")
  test('an answer survives a reload; Clear my answers asks first: cancel keeps it, confirm removes only this language\'s answers and the file then has nothing approved', async ({ browser }) => {
    const { context, page } = await openReview(browser, UI, FLOW_PATH)
    await expect(page.getByTestId('review-bar')).toBeVisible()
    await expect.poll(async () => Number(/^(\d+) on/.exec((await page.getByTestId('review-on-page').textContent()) ?? '')?.[1])).toBeGreaterThan(1)
    const all = await words(page.request)
    const total = all.length
    // changed: the answers of a language are kept under `doc.review.answers.v2.<lang>` (they now say which text they were given for); it was `v1`
    const key = `doc.review.answers.v2.${LANG}`
    const stored = () => page.evaluate((k) => localStorage.getItem(k), key)

    // answer a word, reload: the answer is still there
    const word = await clickAWordOnPage(page, all, new Set())
    await page.getByTestId('review-panel').getByTestId(`review-card-${word.id}`).getByRole('button', { name: 'Looks good' }).click()
    await expect(page.getByTestId('review-progress')).toHaveText(`1 of ${total} words answered`)
    await page.reload()
    await expect(page.getByTestId('review-bar')).toBeVisible()
    await expect(page.getByTestId('review-progress')).toHaveText(`1 of ${total} words answered`)
    expect(await stored()).toContain(word.id)

    // other things in this browser's storage that Clear must leave alone: another language's answers, an unrelated key, the hint's key (already set: the bar was shown)
    await page.evaluate(() => {
      localStorage.setItem('doc.review.answers.v1.nl', '{"x":{"choice":"good"}}')
      localStorage.setItem('unrelated.key', 'keep me')
    })
    const others = () => page.evaluate(() => ({ nl: localStorage.getItem('doc.review.answers.v1.nl'), unrelated: localStorage.getItem('unrelated.key'), hint: localStorage.getItem('doc.review.hint.v1'), language: localStorage.getItem('doc.interface_language') }))
    const othersBefore = await others()
    expect(othersBefore.hint).toBe('seen')
    expect(othersBefore.language).toBe(LANG)

    // Clear, then cancel: the dialog says what it does, and nothing changes
    await page.getByTestId('review-clear').click()
    const dialog = page.getByTestId('review-clear-dialog')
    await expect(dialog).toBeVisible()
    await expect(dialog).toContainText('Clear all your answers?')
    await expect(dialog).toContainText('removes every answer you gave for this language from this browser')
    await expect(dialog).toContainText('cannot be undone')
    await expect(dialog).toContainText('Files you already downloaded are not changed')
    await page.screenshot({ path: join(OUT, 'shots/clear-dialog.png') })
    await page.getByTestId('review-clear-cancel').click()
    await expect(dialog).toHaveCount(0)
    await expect(page.getByTestId('review-progress')).toHaveText(`1 of ${total} words answered`)
    expect(await stored()).toContain(word.id)
    // Escape is a cancel too
    await page.getByTestId('review-clear').click()
    await expect(dialog).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(dialog).toHaveCount(0)
    expect(await stored()).toContain(word.id)

    // Clear, then confirm: the screen is reset, the key is gone, nothing else in storage changed
    await page.getByTestId('review-clear').click()
    await page.getByTestId('review-clear-confirm').click()
    await expect(dialog).toHaveCount(0)
    await expect(page.getByTestId('review-progress')).toHaveText(`0 of ${total} words answered`)
    expect(await stored()).toBeNull()
    expect(await others()).toEqual(othersBefore)
    await expect(page.getByTestId('review-panel')).toBeHidden()
    // the list shows the word as not answered
    await page.getByTestId('review-list-open').click()
    await expect(page.getByTestId('review-list').getByTestId(`review-card-${word.id}`)).toHaveAttribute('data-state', 'todo')
    await page.getByTestId('review-list-close').click()
    // a reload does not bring it back
    await page.reload()
    await expect(page.getByTestId('review-bar')).toBeVisible()
    await expect(page.getByTestId('review-progress')).toHaveText(`0 of ${total} words answered`)
    // and the file the reviewer downloads now has nothing approved for that word (or any other)
    const rows = await downloadedRows(page)
    const row = rows.find((r) => r[0] === word.id) ?? []
    expect([row[5], row[6]]).toEqual(['', ''])
    expect(rows.filter((r) => r[5] !== '' || r[6] !== '')).toEqual([])
    await context.close()
  })

  // ---- an answer belongs to the text it was given for, and two tabs share the answers (docs/REVIEW-MODE.md, "Answers and deploys" and "Two tabs")
  test('an answer stored for another text of a word, or before answers said which text, is not counted, is not in the file, and its card says so with the earlier wording in the box; two tabs do not undo each other and Clear in one empties the other', async ({ browser }) => {
    const { context, page } = await openReview(browser, UI, FLOW_PATH)
    await expect(page.getByTestId('review-bar')).toBeVisible()
    const all = await words(page.request)
    const total = all.length
    // the word list says which text each word is: the hash of its English and of its draft
    for (const w of all) expect([w.english_hash, w.draft_hash].every((h) => /^[0-9a-f]{8}$/.test(h ?? '')), w.id).toBe(true)
    // four document words with plain text (they are in the list whatever the page shows)
    const plain = all.filter((w) => w.kind === 'document' && !w.english.includes('{') && /\p{L}/u.test(w.english)).sort((a, b) => (a.id < b.id ? -1 : 1))
    const [changed, old, kept, extra] = plain
    if (!changed || !old || !kept || !extra) throw new Error('the language has fewer than four plain document words')
    // what a browser holds after a deploy changed the draft of one word: an answer with a wording for the draft of before, an answer for the text as it is, and an answer
    // of the time before answers said which text they were given for (the key `v1`)
    await page.evaluate(
      ({ lang, changed, old, kept }) => {
        localStorage.setItem(`doc.review.answers.v2.${lang}`, JSON.stringify({ [changed.id]: { choice: 'change', text: 'Un ancien texte', en: changed.english_hash, draft: '00000000' }, [kept.id]: { choice: 'good', en: kept.english_hash, draft: kept.draft_hash } }))
        localStorage.setItem(`doc.review.answers.v1.${lang}`, JSON.stringify({ [old.id]: { choice: 'good' } }))
      },
      { lang: LANG, changed, old, kept }
    )
    await page.reload()
    await expect(page.getByTestId('review-bar')).toBeVisible()
    // only the answer given for the text as it is now counts
    await expect(page.getByTestId('review-progress')).toHaveText(`1 of ${total} words answered`)
    await page.getByTestId('review-list-open').click()
    const listEl = page.getByTestId('review-list')
    const card = (id: string) => listEl.getByTestId(`review-card-${id}`)
    await expect(card(kept.id)).toHaveAttribute('data-state', 'done')
    await expect(listEl.getByTestId(`review-changed-${kept.id}`)).toBeHidden()
    // the draft changed after the answer: not answered, nothing pressed, one quiet line, and the earlier wording in the box
    await expect(card(changed.id)).toHaveAttribute('data-state', 'todo')
    await expect(listEl.getByTestId(`review-changed-${changed.id}`)).toHaveText('The English or the draft of this entry changed after you answered. Your answer is not counted. Please look again and answer. Your earlier wording is in the box. Press "Change it to" if it still fits.')
    await expect(listEl.getByTestId(`review-text-${changed.id}`)).toBeVisible()
    await expect(listEl.getByTestId(`review-text-${changed.id}`)).toHaveValue('Un ancien texte')
    for (const name of ['Looks good', 'Change it to', 'Skip']) await expect(card(changed.id).getByRole('button', { name })).toHaveAttribute('aria-pressed', 'false')
    // an answer of the old key: not answered, and the line says why
    await expect(card(old.id)).toHaveAttribute('data-state', 'todo')
    await expect(listEl.getByTestId(`review-changed-${old.id}`)).toHaveText('You answered this entry before the page could tell whether its text changed afterwards. Your answer is not counted. Please look again and answer.')
    await page.screenshot({ path: join(OUT, 'shots/answer-for-another-text.png') })
    // the file: nothing approved for the two, and the row that is approved says which text it was answered for
    await page.getByTestId('review-list-close').click()
    let rows = await downloadedRows(page)
    const row = (id: string): string[] => rows.find((r) => r[0] === id) ?? []
    expect([row(changed.id)[5], row(changed.id)[6]]).toEqual(['', ''])
    expect([row(old.id)[5], row(old.id)[6]]).toEqual(['', ''])
    expect([row(kept.id)[5], row(kept.id)[6]]).toEqual(['yes', ''])
    expect(row(kept.id)[4].endsWith(` | Answered for: English ${kept.english_hash}, draft ${kept.draft_hash}`)).toBe(true)
    expect(rows.filter((r) => r[5] !== '').map((r) => r[0])).toEqual([kept.id])
    expect(rows.filter((r) => r[4].includes('Answered for: ')).map((r) => r[0])).toEqual([kept.id])
    // the reviewer takes the earlier wording for the text as it is now: it counts, and the line goes
    await page.getByTestId('review-list-open').click()
    await card(changed.id).getByRole('button', { name: 'Change it to' }).click()
    await expect(card(changed.id)).toHaveAttribute('data-state', 'done')
    await expect(listEl.getByTestId(`review-changed-${changed.id}`)).toBeHidden()
    await expect(page.getByTestId('review-progress')).toHaveText(`2 of ${total} words answered`)

    // a second tab of the same address, on another app, on the same language
    const stored = () => page.evaluate((lang) => Object.keys(JSON.parse(localStorage.getItem(`doc.review.answers.v2.${lang}`) ?? '{}') as Record<string, unknown>).sort(), LANG)
    const second = await context.newPage()
    await second.goto(`${UI}/stet/source_languages?review=${LANG}`)
    await expect(second.getByTestId('review-bar')).toBeVisible()
    await expect(second.getByTestId('review-progress')).toHaveText(`2 of ${total} words answered`)
    await second.getByTestId('review-list-open').click()
    const secondList = second.getByTestId('review-list')
    // an answer in the second tab is added to the first tab's, and the first tab shows it without a reload
    await secondList.getByTestId(`review-card-${old.id}`).getByRole('button', { name: 'Looks good' }).click()
    await expect(second.getByTestId('review-progress')).toHaveText(`3 of ${total} words answered`)
    await expect(page.getByTestId('review-progress')).toHaveText(`3 of ${total} words answered`)
    await expect(card(old.id)).toHaveAttribute('data-state', 'done')
    await expect(listEl.getByTestId(`review-changed-${old.id}`)).toBeHidden()
    // and an answer in the first tab does not remove the second tab's
    await card(extra.id).getByRole('button', { name: 'Looks good' }).click()
    await expect(page.getByTestId('review-progress')).toHaveText(`4 of ${total} words answered`)
    await expect(second.getByTestId('review-progress')).toHaveText(`4 of ${total} words answered`)
    expect(await stored()).toEqual([changed.id, extra.id, kept.id, old.id].sort())
    // Clear my answers in the second tab: the first tab, still open on its list, is emptied too
    await secondList.getByTestId('review-list-close').click()
    await second.getByTestId('review-clear').click()
    await second.getByTestId('review-clear-confirm').click()
    await expect(second.getByTestId('review-progress')).toHaveText(`0 of ${total} words answered`)
    await expect(page.getByTestId('review-progress')).toHaveText(`0 of ${total} words answered`)
    for (const w of [changed, old, kept, extra]) await expect(card(w.id)).toHaveAttribute('data-state', 'todo')
    await expect(listEl.getByTestId(`review-text-${changed.id}`)).toBeHidden()
    expect(await page.evaluate((lang) => [localStorage.getItem(`doc.review.answers.v2.${lang}`), localStorage.getItem(`doc.review.answers.v1.${lang}`)], LANG)).toEqual([null, null])
    // the first tab answers after the Clear: only that answer is kept (the answers of before do not come back), in both tabs and in the file
    await card(kept.id).getByRole('button', { name: 'Looks good' }).click()
    await expect(page.getByTestId('review-progress')).toHaveText(`1 of ${total} words answered`)
    await expect(second.getByTestId('review-progress')).toHaveText(`1 of ${total} words answered`)
    expect(await stored()).toEqual([kept.id])
    rows = await downloadedRows(second)
    expect(rows.filter((r) => r[5] !== '' || r[6] !== '').map((r) => r[0])).toEqual([kept.id])
    await context.close()
  })

  // ---- the answer mode switch and its hint (docs/REVIEW-MODE.md, "Moving between pages")
  test('the answer mode switch says its effect in plain words, keeps aria-pressed right, and its hint is shown once per browser (not per page) under a key Clear does not remove', async ({ browser }) => {
    const context = await browser.newContext({ viewport: { width: 1200, height: 900 } })
    const page = await context.newPage()
    await page.goto(`${UI}${FLOW_PATH}?review=${LANG}`)
    const pick = page.getByTestId('review-pick')
    await expect(pick).toBeVisible()
    await expect(pick).toHaveText("Answer mode: on. Turn off to use the page's own buttons")
    await expect(pick).toHaveAttribute('aria-pressed', 'true')
    const hint = page.getByTestId('review-pick-hint')
    await expect(hint).toBeVisible()
    await expect(hint).toContainText("pressing a yellow word opens the answer box, and the page's own buttons (such as Next) do not work")
    await expect(hint).toContainText('press the Answer mode switch to turn it off')
    expect(await page.evaluate(() => localStorage.getItem('doc.review.hint.v1'))).toBe('seen')
    await page.screenshot({ path: join(OUT, 'shots/answer-mode-hint.png') })
    await pick.click()
    await expect(pick).toHaveText('Answer mode: off. Turn on to click words and answer')
    await expect(pick).toHaveAttribute('aria-pressed', 'false')
    await expect(hint).toHaveCount(0) // pressing the switch is the reviewer finding it: the hint goes
    await pick.click()
    await expect(pick).toHaveText("Answer mode: on. Turn off to use the page's own buttons")
    await expect(pick).toHaveAttribute('aria-pressed', 'true')
    // another page of the same browser (the wizard's next step by address, a reload): the hint is not shown again
    await page.reload()
    await expect(page.getByTestId('review-bar')).toBeVisible()
    await expect(page.getByTestId('review-pick-hint')).toHaveCount(0)
    const second = await context.newPage()
    await second.goto(`${UI}/stet/source_languages?review=${LANG}`)
    await expect(second.getByTestId('review-bar')).toBeVisible()
    await expect(second.getByTestId('review-pick-hint')).toHaveCount(0)
    // Clear my answers does not remove the key of the hint
    await second.getByTestId('review-clear').click()
    await second.getByTestId('review-clear-confirm').click()
    expect(await second.evaluate(() => localStorage.getItem('doc.review.hint.v1'))).toBe('seen')
    await second.reload()
    await expect(second.getByTestId('review-pick-hint')).toHaveCount(0)
    await context.close()
    // a different browser (a new context, no storage) sees it again
    const fresh = await browser.newContext()
    const again = await fresh.newPage()
    await again.goto(`${UI}${FLOW_PATH}?review=${LANG}`)
    await expect(again.getByTestId('review-pick-hint')).toBeVisible()
    await fresh.close()
  })

  // Moving between pages. While answer mode is on, a press on a marked word opens the review box and the page's own button does not act (as before, unchanged); with the switch off
  // the page's own buttons work. The first step of each wizard: pick a value on the page (a language), switch answer mode off, press the page's own Next, see the next step with its
  // words marked, switch answer mode on, press a word, see the box.
  for (const app of [
    { name: 'Passages', path: '/passages/language', next: /\/passages\/passages$/ },
    { name: 'DOC', path: '/languages', next: /\/books$/ }
  ]) {
    test(`${app.name}: with answer mode off the page's own Next works, the next step's words are marked, and with it on again a marked word opens the box`, async ({ browser }) => {
      test.setTimeout(180_000)
      const { context, page } = await openReview(browser, UI, app.path)
      await expect(page.getByTestId('review-bar')).toBeVisible()
      const all = await words(page.request)
      // a value picked on the page: the first language of the list (the page's own control, a checkbox in this step; the radio controls of the wizards are the Gateway/Heart filter of
      // small screens and the settings of the last step)
      const language = page.locator('input[type=checkbox][id^="lang-code-"]').first()
      await expect(language).toBeAttached({ timeout: 90_000 })
      await language.check()
      await expect(language).toBeChecked()
      // answer mode off: the page's own Next acts
      await page.getByTestId('review-pick').click()
      await expect(page.getByTestId('review-pick')).toHaveAttribute('aria-pressed', 'false')
      await page.locator('button.next-button:visible').first().click()
      await page.waitForURL(app.next, { timeout: 90_000 })
      // the next step shows, and its words are marked (counted as on this page)
      await expect.poll(async () => Number(/^(\d+) on/.exec((await page.getByTestId('review-on-page').textContent()) ?? '')?.[1]), { timeout: 90_000 }).toBeGreaterThan(0)
      // answer mode on again: a marked word opens the box
      await page.getByTestId('review-pick').click()
      await expect(page.getByTestId('review-pick')).toHaveAttribute('aria-pressed', 'true')
      const word = await clickAWordOnPage(page, all, new Set())
      await expect(page.getByTestId('review-panel').getByTestId(`review-card-${word.id}`)).toBeVisible()
      await page.screenshot({ path: join(OUT, `shots/${app.name.toLowerCase()}-next-step.png`) })
      await context.close()
    })

    test(`${app.name}: with answer mode on, pressing the word of the page's own Next opens the review box and the page does not move (unchanged)`, async ({ browser }) => {
      test.setTimeout(180_000)
      const { context, page } = await openReview(browser, UI, app.path)
      await expect(page.getByTestId('review-bar')).toBeVisible()
      const language = page.locator('input[type=checkbox][id^="lang-code-"]').first()
      await expect(language).toBeAttached({ timeout: 90_000 })
      await language.check()
      const label = page.locator('button.next-button:visible span').first()
      await expect(label).toBeVisible()
      await expect.poll(async () => Number(/^(\d+) on/.exec((await page.getByTestId('review-on-page').textContent()) ?? '')?.[1])).toBeGreaterThan(0)
      const box = await label.boundingBox()
      if (!box) throw new Error('no box for the Next label')
      const url = page.url()
      await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2)
      await expect(page.getByTestId('review-panel').getByTestId('review-card-common_next')).toBeVisible()
      await page.waitForTimeout(1500)
      expect(page.url()).toBe(url)
      await context.close()
    })
  }

  // ---- the plural dialog (docs/REVIEW-MODE.md, "What the list shows")
  test('fr common_findings_note: each plural line says which numbers it is used for, shows an example number in place of #, and the hint says to keep # and the pieces', async ({ browser }) => {
    const { context, page } = await openReview(browser, UI, FLOW_PATH)
    await expect(page.getByTestId('review-bar')).toBeVisible()
    await page.getByTestId('review-list-open').click()
    const card = page.getByTestId('review-list').getByTestId('review-card-common_findings_note')
    await card.scrollIntoViewIfNeeded()
    // the browser's own rules decide what is shown: ask them the same questions
    const rules = await page.evaluate(() => {
      const fr = new Intl.PluralRules('fr')
      return { zero: fr.select(0), one: fr.select(1), two: fr.select(2), million: fr.select(1_000_000) }
    })
    expect([rules.zero, rules.one, rules.two]).toEqual(['one', 'one', 'other'])
    const draft = card.getByTestId('review-draft-common_findings_note')
    const one = draft.locator('.rv-form[data-form=one]')
    await expect(one.locator('.rv-cat')).toHaveText('one: used for 0, 1')
    await expect(one).toContainText('1 note concernant ce document')
    await expect(card.getByTestId('review-draft-common_findings_note-raw-one')).toContainText('As written: # note concernant ce document')
    const other = draft.locator('.rv-form[data-form=other]')
    await expect(other.locator('.rv-cat')).toHaveText('other: used for 2 to 999,999 and every other number')
    await expect(other).toContainText('2 notes concernant ce document')
    await expect(card.getByTestId('review-draft-common_findings_note-raw-other')).toContainText('As written: # notes concernant ce document')
    if (rules.million === 'many') {
      const many = draft.locator('.rv-form[data-form=many]')
      await expect(many.locator('.rv-cat')).toHaveText(/^many: used for 1,000,000, 2,000,000 and so on$/)
      await expect(many).toContainText(/1\s000\s000 notes concernant ce document/)
    } else await expect(draft.locator('.rv-form[data-form=many]')).toHaveCount(0)
    // the English side is read by English rules
    const english = card.getByTestId('review-english-common_findings_note')
    await expect(english.locator('.rv-form[data-form=one] .rv-cat')).toHaveText('one: used for 1')
    await expect(english.locator('.rv-form[data-form=one]')).toContainText('1 note about this document')
    await expect(english.locator('.rv-form[data-form=other] .rv-cat')).toHaveText('other: used for 0, 2 and every larger number')
    await expect(english.locator('.rv-form[data-form=other]')).toContainText('2 notes about this document')
    // the hint: # stands for the number and is kept; this message has no other piece in curly brackets
    const hint = card.getByTestId('review-plural-hint-common_findings_note')
    await expect(hint).toContainText('The line shows an example number where the text has #.')
    await expect(hint).toContainText('In your text, # stands for the number: keep it as it is.')
    await expect(hint).not.toContainText('curly brackets')
    // the stored text is not changed: the file keeps the raw text
    const rows = await (async () => {
      await page.getByTestId('review-list-close').click()
      return downloadedRows(page)
    })()
    const all = await words(page.request)
    const found = all.find((x) => x.id === 'common_findings_note')
    expect(rows.find((r) => r[0] === 'common_findings_note')?.[3]).toBe(found?.draft)
    expect(rows.find((r) => r[0] === 'common_findings_note')?.[2]).toBe(found?.english)
    await page.getByTestId('review-list-open').click()
    await page.getByTestId('review-list').getByTestId('review-card-common_findings_note').scrollIntoViewIfNeeded()
    await page.screenshot({ path: join(OUT, 'shots/list-plural-fr.png') })
    // a message whose plural lines also hold a piece in curly brackets (doc_items_hidden: `({count}) élément masqué`): the hint says to keep the pieces too
    const piece = page.getByTestId('review-list').getByTestId('review-plural-hint-doc_items_hidden')
    await piece.scrollIntoViewIfNeeded()
    await expect(piece).toContainText('In your text, # stands for the number: keep it as it is.')
    await expect(piece).toContainText('Keep the pieces in curly brackets as they are too: {count}.')
    await context.close()
  })
})
