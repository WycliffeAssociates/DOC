// DOC's own UI (frontend/): the basket shows every book chosen (FE-6), and the document request does not hang when the network or the server fails or the job does not finish
// (FE-2, FE-3). The wizard is driven for real, on the stack's own data (English, then the books and the resource of the day); only the answers of the document request and of the
// task status are stubbed where the test needs a failure that a healthy stack does not give (a dropped connection, a 502 page, a job that never ends).
//   1. FE-6: seven books chosen, five shown in the basket and the rest behind "(N) items hidden": the count is the real number and the last book can be seen and removed.
//   2. FE-2: the POST does not answer (connection dropped), and it answers with a page that is not JSON (a 502 from a proxy): the page says something went wrong, offers no endless progress bar,
//      and does not ask the browser to warn about leaving.
//   3. FE-3: a job that never ends: the page stops asking after its time limit and says so; a person who leaves the page is not followed by the polling.
import { expect, test } from '@playwright/test'
import type { Page } from '@playwright/test'

const UI = process.env.UI_BASE ?? 'http://localhost:8001'
const LANGUAGES = `${UI}/languages`

test.use({ viewport: { width: 1200, height: 800 }, locale: 'en-US' })

const bookBox = (page: Page, code: string) => page.getByRole('checkbox', { name: new RegExp(` ${code}$`) })
const next = (page: Page) => page.locator('button.next-button:visible')

async function toBooks(page: Page) {
  await page.goto(LANGUAGES)
  await expect(page.getByText('English').first()).toBeVisible({ timeout: 90_000 })
  await page.getByText('English').first().click()
  await next(page).click()
  await expect(page.getByPlaceholder('Search NT books')).toBeVisible({ timeout: 90_000 })
}

/** Through the wizard to the settings page with Generate File ready: English, Jude, the first resource type the stack offers. */
async function toSettings(page: Page) {
  await toBooks(page)
  await bookBox(page, 'jud').check({ timeout: 90_000 })
  await next(page).click()
  await page.waitForURL('**/resource_types', { timeout: 90_000 })
  const rows = page.locator('label[for^=lang0-resourcetype-]')
  await expect(rows.first()).toBeVisible({ timeout: 120_000 })
  await rows.first().click()
  await next(page).click()
  await page.waitForURL('**/settings', { timeout: 90_000 })
  await expect(page.getByRole('button', { name: 'Generate File' })).toBeVisible({ timeout: 60_000 })
}

const CORS = { 'access-control-allow-origin': '*', 'access-control-allow-headers': '*', 'access-control-allow-methods': 'GET,POST,OPTIONS' }
const isDocumentPost = (url: string, method: string) => method === 'POST' && /\/documents(_docx)?$/.test(new URL(url).pathname)

/** A clock the test can move: every `Date.now()` of the page is this much later (the page's own limit on waiting is measured with it). */
async function movableClock(page: Page) {
  await page.addInitScript(() => {
    const real = Date.now.bind(Date)
    ;(window as unknown as { __skewMs: number }).__skewMs = 0
    Date.now = () => real() + (window as unknown as { __skewMs: number }).__skewMs
  })
}
const moveClock = (page: Page, ms: number) =>
  page.evaluate((m) => {
    ;(window as unknown as { __skewMs: number }).__skewMs += m
  }, ms)

/** The page asks the browser to warn before leaving only while a document is being made: closing it runs the `beforeunload` handlers, and a warning shows as a dialog. The page is closed afterwards. */
async function leavesWithoutWarning(page: Page): Promise<boolean> {
  let warned = false
  page.on('dialog', (dialog) => {
    warned = warned || dialog.type() === 'beforeunload'
    void dialog.accept()
  })
  await page.close({ runBeforeUnload: true })
  return !warned
}

test('FE-6: every book chosen is in the basket: five shown, the others behind the count, and the count is right', async ({ page }) => {
  test.setTimeout(240_000)
  await toBooks(page)
  const codes = ['mat', 'mrk', 'luk', 'jhn', 'act', 'rom', '1co']
  for (const code of codes) await bookBox(page, code).check({ timeout: 90_000 })
  // seven chosen: five shown, two hidden (the last one used to be left out of both: "(1) items hidden" and a book that could not be seen)
  await expect(page.getByText('(2) items hidden')).toBeVisible()
  await page.locator('.collapse input[type="checkbox"]').first().check({ force: true })
  for (const code of codes) await expect(page.getByText(`(${code})`, { exact: true }), `${code} is in the basket`).toHaveCount(1)
  for (const code of codes) await expect(page.getByText(`(${code})`, { exact: true }).first()).toBeVisible()
})

test.describe('the document request fails (FE-2)', () => {
  test('the connection is dropped: the page says something went wrong and does not wait for a document', async ({ page }) => {
    test.setTimeout(360_000)
    await page.route('**/documents*', (route) => (isDocumentPost(route.request().url(), route.request().method()) ? route.abort('failed') : route.fallback()))
    await toSettings(page)
    await page.getByRole('button', { name: 'Generate File' }).click()
    await expect(page.getByText('We could not make your document')).toBeVisible({ timeout: 30_000 })
    await expect(page.getByText('Something went wrong. Please try again.')).toBeVisible()
    expect(await leavesWithoutWarning(page), 'nothing is being made: no warning before leaving').toBe(true)
  })

  test('the answer is a page, not JSON (a proxy\'s 502): the same', async ({ page }) => {
    test.setTimeout(360_000)
    await page.route('**/documents*', (route) =>
      isDocumentPost(route.request().url(), route.request().method())
        ? route.fulfill({ status: 502, headers: { ...CORS, 'content-type': 'text/html' }, body: '<html><body>502 Bad Gateway</body></html>' })
        : route.fallback()
    )
    await toSettings(page)
    await page.getByRole('button', { name: 'Generate File' }).click()
    await expect(page.getByText('We could not make your document')).toBeVisible({ timeout: 30_000 })
    expect(await leavesWithoutWarning(page)).toBe(true)
  })
})

test.describe('a job that does not finish (FE-3)', () => {
  /** The POST answers with a task, and the task is for ever STARTED. Returns the number of status requests so far. */
  async function stubNeverEndingJob(page: Page) {
    const polls = { n: 0 }
    await page.route('**/documents*', (route) => {
      if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers: CORS })
      return isDocumentPost(route.request().url(), route.request().method()) ? route.fulfill({ json: { task_id: 'never-ends' }, headers: CORS }) : route.fallback()
    })
    await page.route('**/task_status/never-ends', (route) => {
      if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers: CORS })
      polls.n += 1
      return route.fulfill({ json: { state: 'STARTED' }, headers: CORS })
    })
    return polls
  }

  test('after its time limit the page stops asking and says something went wrong', async ({ page }) => {
    test.setTimeout(360_000)
    await movableClock(page)
    const polls = await stubNeverEndingJob(page)
    await toSettings(page)
    await page.getByRole('button', { name: 'Generate File' }).click()
    await expect.poll(() => polls.n, { timeout: 30_000 }).toBeGreaterThan(0) // it is asking
    await expect(page.getByText('We could not make your document')).toHaveCount(0)
    await moveClock(page, 46 * 60_000) // 46 minutes later
    await expect(page.getByText('We could not make your document')).toBeVisible({ timeout: 30_000 })
    await expect(page.getByText('Something went wrong. Please try again.')).toBeVisible()
    await page.waitForTimeout(1_000)
    const asked = polls.n
    await page.waitForTimeout(12_000)
    expect(polls.n, 'it asked no more after it gave up').toBe(asked)
    expect(await leavesWithoutWarning(page), 'it is not making anything any more: no warning before leaving').toBe(true)
  })

  test('a person who leaves the page is not followed by the polling', async ({ page }) => {
    test.setTimeout(360_000)
    const polls = await stubNeverEndingJob(page)
    await toSettings(page)
    await page.getByRole('button', { name: 'Generate File' }).click()
    await expect.poll(() => polls.n, { timeout: 30_000 }).toBeGreaterThan(0)
    await page.goBack() // the page the settings came from: the settings page is gone
    await expect(page.getByRole('button', { name: 'Generate File' })).toHaveCount(0)
    await page.waitForTimeout(2_000) // an answer that was on its way lands
    const asked = polls.n
    await page.waitForTimeout(13_000) // two more rounds of the 5-second timer
    expect(polls.n, 'no status request after the page was left').toBe(asked)
  })
})
