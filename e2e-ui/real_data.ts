// What a spec that runs on the real data of the day does when the data (or the page) does not offer what it needs.
//
// On a developer's machine it is skipped with the reason: the stack in front of them may be any stack. In CI (`CI` is set in every Playwright step that runs these specs)
// it fails with the same reason. A spec that is skipped there proves nothing, and a job whose real-data specs all skip is green: if the catalog stops offering a language the
// lane relies on, or a regression hides the checkbox, that is a finding to read, not a pass.
import { test } from '@playwright/test'

/** Continue when `available`; otherwise skip the test (not in CI) or fail it (in CI), with `why` as the reason. */
export function skipUnlessAvailable(available: boolean, why: string): void {
  if (available) return
  if (process.env.CI) throw new Error(`${why}: in CI this real-data spec must run, not skip`)
  test.skip(true, why)
}
