// Review mode (a spike, docs/REVIEW-MODE.md) through the real stack: a review address, the drafts of one language shown to that session only, the marked words, the answer panel, the
// answers kept in the browser, the list of every word, the file the reviewer downloads, and the gate (off by default, allowed hosts only).
//
// One file for both settings of the review switch. The job says which one the stack runs (REVIEW_EXPECT=on|off) and the stack's approval switch stays `required` in both:
//   off  review mode does not exist: the API has no review route, a review address changes nothing in the page, no review code is requested, the pages are as they were;
//   on   (DOC_REVIEW_HOSTS=localhost) the address on `localhost` opens a review session on DOC's, the Passages and the STET pages; the same address on `127.0.0.1`, a host that is
//        not on the list, does nothing: no review code is sent, no draft is asked for or shown.
// The words come from the real catalog (the API's own review route); nothing is stubbed. The file the test downloads is written to REVIEW_RESULTS_DIR for the job to feed to
// `ci/approve_labels.py` (a dry run), with the number of rows the test answered.
import { expect, test } from '@playwright/test'
import type { Browser, Page } from '@playwright/test'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

const UI = process.env.UI_BASE ?? 'http://localhost:8001'
const UI_OTHER_HOST = UI.replace('localhost', '127.0.0.1')
const API = process.env.API_BASE ?? 'http://localhost:5005'
const EXPECT = process.env.REVIEW_EXPECT ?? 'on'
const OUT = process.env.REVIEW_RESULTS_DIR ?? '/results/review'
const LANG = 'fr'

type Word = { id: string; kind: 'web' | 'document'; english: string; draft: string }

const APPS = [
  { name: 'DOC', path: '/languages' },
  { name: 'Passages', path: '/passages/language' },
  { name: 'STET', path: '/stet/source_languages' }
]

async function words(request: Page['request']): Promise<Word[]> {
  const r = await request.get(`${API}/l10n/review/words/${LANG}`, { headers: { Origin: UI } })
  expect(r.status()).toBe(200)
  return ((await r.json()) as { words: Word[] }).words
}

/** Every request a page makes, and every script it is given. */
function watch(page: Page) {
  const urls: string[] = []
  const scripts: string[] = []
  const methods: string[] = []
  page.on('request', (req) => {
    urls.push(req.url())
    methods.push(req.method())
  })
  page.on('response', async (res) => {
    if ((res.headers()['content-type'] ?? '').includes('javascript')) scripts.push(await res.text().catch(() => ''))
  })
  return { urls, scripts, methods }
}

/** The centre of the first place on the page (outside the review panel) where a text node is exactly `text`, scrolled into view. */
async function centreOf(page: Page, text: string): Promise<{ x: number; y: number } | null> {
  return page.evaluate((wanted) => {
    const root = document.getElementById('doc-review-root')
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT)
    for (let n = walker.nextNode(); n; n = walker.nextNode()) {
      if (root?.contains(n) || (n as Text).data.trim() !== wanted) continue
      const el = n.parentElement
      if (!el || getComputedStyle(el).visibility === 'hidden') continue
      el.scrollIntoView({ block: 'center' })
      const range = document.createRange()
      range.selectNodeContents(n)
      const r = range.getBoundingClientRect()
      if (r.width > 0 && r.height > 0 && r.top >= 0 && r.bottom <= innerHeight && r.left >= 0 && r.right <= innerWidth) return { x: r.left + r.width / 2, y: r.top + r.height / 2 }
    }
    return null
  }, text)
}

/** Click, on the page, the first word of the list whose draft is shown as a text there; returns it. */
async function clickAWordOnPage(page: Page, candidates: Word[], skip: Set<string>): Promise<Word> {
  for (const w of candidates) {
    if (skip.has(w.id) || w.kind !== 'web' || w.draft.includes('{') || w.draft.trim().length < 3) continue
    const at = await centreOf(page, w.draft.trim())
    if (!at) continue
    await page.mouse.click(at.x, at.y)
    const card = page.getByTestId('review-panel').getByTestId(`review-card-${w.id}`)
    if (await card.isVisible()) return w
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

test.describe('review mode is off', () => {
  test.skip(EXPECT !== 'off', 'this stack runs with review mode on')

  test('the API has no review route, whatever the host: the answer is the one of any route that does not exist', async ({ request }) => {
    const nothing = await request.get(`${API}/no/such/route`)
    expect(nothing.status()).toBe(404)
    const nothingBody = await nothing.text()
    for (const origin of [UI, UI_OTHER_HOST, 'https://doc-dev.walink.org']) {
      for (const path of ['/l10n/review/status', `/l10n/review/words/${LANG}`]) {
        const r = await request.get(`${API}${path}`, { headers: { Origin: origin } })
        expect(r.status(), `${path} from ${origin}`).toBe(404)
        expect(await r.text(), `${path} from ${origin}`).toBe(nothingBody)
      }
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
      expect(await b.locator('body').innerText()).toBe(await a.locator('body').innerText())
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

test.describe('review mode is on for localhost only', () => {
  test.skip(EXPECT !== 'on', 'this stack runs with review mode off')

  test('the gate: the allowed host is answered, every other host gets the answer of a route that does not exist', async ({ request }) => {
    const ok = await request.get(`${API}/l10n/review/status`, { headers: { Origin: UI } })
    expect(ok.status()).toBe(200)
    expect(await ok.json()).toEqual({ review: 'on' })
    for (const origin of [UI_OTHER_HOST, 'https://doc.bibleineverylanguage.org', 'https://doc-dev.walink.org']) {
      for (const path of ['/l10n/review/status', `/l10n/review/words/${LANG}`]) {
        const r = await request.get(`${API}${path}`, { headers: { Origin: origin } })
        expect(r.status(), `${path} from ${origin}`).toBe(404)
        expect((await r.body()).length, `${path} from ${origin}: nothing is sent`).toBe(0)
      }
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

  test('a not allowed host: the review address does nothing, no review code is sent and no draft is asked for or shown', async ({ browser }) => {
    const context = await browser.newContext()
    const page = await context.newPage()
    const seen = watch(page)
    await page.goto(`${UI_OTHER_HOST}/passages/language?review=${LANG}`)
    await page.waitForLoadState('networkidle')
    await expect(page.locator('#doc-review-root')).toHaveCount(0)
    expect(await page.locator('html').getAttribute('lang')).toBe('en')
    expect(seen.urls.filter((u) => u.includes('/l10n/review/'))).toEqual([`${API}/l10n/review/status`])
    expect(seen.urls.some((u) => u.includes('/l10n/web/catalog/'))).toBe(false)
    expect(seen.scripts.some((s) => s.includes('doc-review-root'))).toBe(false)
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

  test('answers are kept in the browser, survive a reload, fill the list, and are downloaded as the file the approve script reads', async ({ browser }) => {
    const { context, page, seen } = await openReview(browser, UI, '/passages/language')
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

    // nothing was sent anywhere: every request of the session is a read (GET) from the page's own site or the platform's own API
    expect(seen.methods.filter((m) => m !== 'GET')).toEqual([])
    expect(seen.urls.filter((u) => !u.startsWith(UI) && !u.startsWith(API) && !u.startsWith('data:') && !u.startsWith('blob:'))).toEqual([])
    await context.close()
  })
})
