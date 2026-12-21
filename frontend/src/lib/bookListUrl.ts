// The address of the book list the books page (wizard step 2) asks for. It carries `with_text=true`: the backend then leaves out a book for which the chosen language has no text in any
// resource type (with two languages: a book neither of them has text for), so nobody chooses a book that step 3 can offer nothing for. The flag is only DOC's step 2 asking: Passages,
// STET and the Reviewer's Guide read the same routes without it and get the list as it was. A backend that does not know the flag (DOC's FastAPI) ignores it. Nothing here imports
// Svelte, a store or the environment, so a unit test can read it.

export const WITH_TEXT_FLAG = 'with_text'

/**
 * `<api><shared>/<l0>/<l1>` for two languages, `<api><list><l0>` for one, with the flag. `sharedBookCodesUrl` and `bookCodesUrl` are the paths with their trailing slash
 * (`/shared_book_codes/`, `/book_codes_for_lang/`), as the environment keeps them.
 */
export function bookListUrl(
  apiRootUrl: string,
  sharedBookCodesUrl: string,
  bookCodesUrl: string,
  langCode0: string,
  langCode1?: string
): string {
  const path = langCode1
    ? `${apiRootUrl}${sharedBookCodesUrl}${langCode0}/${langCode1}`
    : `${apiRootUrl}${bookCodesUrl}${langCode0}`
  return `${path}?${WITH_TEXT_FLAG}=true`
}
