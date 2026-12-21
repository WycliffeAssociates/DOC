// The books page (wizard step 2) asks for the book list that leaves out the books with no text, for one language and for two.
import { describe, expect, it } from 'vitest'
import { bookListUrl } from './bookListUrl'

const API = 'http://localhost:5005'
const SHARED = '/shared_book_codes/'
const LIST = '/book_codes_for_lang/'

describe('bookListUrl', () => {
  it('asks for the list of one language with the flag', () => {
    expect(bookListUrl(API, SHARED, LIST, 'gu')).toBe(
      'http://localhost:5005/book_codes_for_lang/gu?with_text=true'
    )
  })

  it('asks for the shared list of two languages with the flag', () => {
    expect(bookListUrl(API, SHARED, LIST, 'gu', 'hi')).toBe(
      'http://localhost:5005/shared_book_codes/gu/hi?with_text=true'
    )
  })

  it('is a URL whose only query parameter is the flag, whatever the root', () => {
    for (const root of [API, '', 'https://doc.example.org/api']) {
      const url = new URL(bookListUrl(root, SHARED, LIST, 'en'), 'http://base.test')
      expect([...url.searchParams.keys()]).toEqual(['with_text'])
      expect(url.searchParams.get('with_text')).toBe('true')
    }
  })
})
