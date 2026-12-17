// Review mode: finding the marked words in the live page and marking them so the reviewer can pick them.
//
//  * Text: the mark is removed from the text node (the node itself stays where it is, so the page's own updates of it go on working) and the word's place in it is kept as a
//    range. Ranges are shown with the browser's custom highlight (`::highlight`), which changes nothing in the page's structure.
//  * Attributes (`placeholder`, `title`, `aria-label`, `alt`): the mark is removed from the value and the element gets `data-review-attr` (a list of word indexes) and an outline.
//  * A word inside a generated document (the Word file, the PDF) is not in the page: it is answered in the list.
import { hasMark, parse } from './markers'
import type { Span } from './markers'

export const ATTRIBUTES = ['placeholder', 'title', 'aria-label', 'alt'] as const

type Highlighter = { set(name: string, value: unknown): unknown; delete(name: string): unknown }
type HighlightCtor = new (...ranges: Range[]) => unknown

export type Status = 'todo' | 'done' | 'skip'

/** The marked words of a page. `status` says how a word stands (to do, answered, skipped), for its colour. */
export class Marking {
  private plain = new WeakMap<Text, string>()
  private spans = new Map<Text, Span[]>()
  private observer: MutationObserver | null = null
  private queued = false

  constructor(
    private doc: Document,
    private status: (index: number) => Status,
    private changed: () => void = () => {}
  ) {}

  /** The review screens are not the page: they are neither scanned nor watched. */
  private mine(node: Node): boolean {
    const el = node.nodeType === 1 ? (node as Element) : node.parentElement
    return !!el?.closest('#doc-review-root')
  }

  start(): void {
    this.scan(this.doc.documentElement)
    this.paint()
    this.observer = new MutationObserver((records) => {
      let theirs = false
      for (const r of records) {
        if (this.mine(r.target)) continue
        theirs = true
        if (r.type === 'childList') r.addedNodes.forEach((n) => this.scan(n))
        else if (r.type === 'characterData' && r.target.nodeType === 3) this.text(r.target as Text)
        else if (r.type === 'attributes' && r.target.nodeType === 1) this.element(r.target as Element)
      }
      if (theirs) this.later() // a change the review screens make to themselves is not a change of the page: no loop
    })
    this.observer.observe(this.doc.documentElement, { childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: [...ATTRIBUTES] })
  }

  stop(): void {
    this.observer?.disconnect()
    this.observer = null
    const h = this.highlights()
    for (const name of ['review-todo', 'review-done', 'review-skip']) h?.delete(name)
  }

  private later(): void {
    if (this.queued) return
    this.queued = true
    queueMicrotask(() => {
      this.queued = false
      this.paint()
      this.changed()
    })
  }

  scan(node: Node): void {
    if (this.mine(node)) return
    if (node.nodeType === 3) return this.text(node as Text)
    if (node.nodeType !== 1 && node.nodeType !== 9 && node.nodeType !== 11) return
    if (node.nodeType === 1) this.element(node as Element)
    const walker = this.doc.createTreeWalker(node, 1 | 4) // elements and texts
    for (let n = walker.nextNode(); n; n = walker.nextNode()) {
      if (this.mine(n)) continue
      if (n.nodeType === 3) this.text(n as Text)
      else this.element(n as Element)
    }
  }

  private text(node: Text): void {
    const data = node.data
    if (hasMark(data)) {
      const { plain, spans } = parse(data)
      this.plain.set(node, plain)
      if (spans.length > 0) this.spans.set(node, spans)
      else this.spans.delete(node)
      node.data = plain
      return
    }
    // no mark in the data: our own removal of one (same text as kept), or the page wrote a text with no marked word
    if (this.spans.has(node) && this.plain.get(node) !== data) {
      this.spans.delete(node)
    }
  }

  private element(el: Element): void {
    for (const name of ATTRIBUTES) {
      const value = el.getAttribute(name)
      if (value === null || !hasMark(value)) continue
      const { plain, spans } = parse(value)
      el.setAttribute(name, plain)
      const known = this.attributeIndexes(el)
      for (const s of spans) if (!known.includes(s.index)) known.push(s.index)
      el.setAttribute('data-review-attr', known.join(' '))
    }
  }

  private attributeIndexes(el: Element): number[] {
    return (el.getAttribute('data-review-attr') ?? '')
      .split(' ')
      .filter((x) => x !== '')
      .map(Number)
  }

  /** Every marked word now in the page, in the order of the page (text first as the page has it, then attributes). */
  indexesOnPage(): number[] {
    const out: number[] = []
    const add = (i: number) => {
      if (!out.includes(i)) out.push(i)
    }
    const walker = this.doc.createTreeWalker(this.doc.body ?? this.doc.documentElement, 1 | 4)
    for (let n = walker.nextNode(); n; n = walker.nextNode()) {
      if (n.nodeType === 3) {
        const spans = this.spans.get(n as Text)
        if (spans && (n as Text).isConnected) spans.forEach((s) => add(s.index))
      } else {
        this.attributeIndexes(n as Element).forEach(add)
      }
    }
    return out
  }

  private highlights(): Highlighter | null {
    const css = (globalThis as unknown as { CSS?: { highlights?: Highlighter } }).CSS
    return css?.highlights ?? null
  }

  /** (Re)build the highlights from the ranges of the text nodes that are still in the page. */
  paint(): void {
    const h = this.highlights()
    const Ctor = (globalThis as unknown as { Highlight?: HighlightCtor }).Highlight
    if (!h || !Ctor) return
    const groups: Record<Status, Range[]> = { todo: [], done: [], skip: [] }
    for (const [node, spans] of this.spans) {
      if (!node.isConnected) {
        this.spans.delete(node)
        continue
      }
      for (const s of spans) {
        if (s.end <= s.start || s.end > node.data.length) continue
        const range = this.doc.createRange()
        range.setStart(node, s.start)
        range.setEnd(node, s.end)
        groups[this.status(s.index)].push(range)
      }
    }
    h.set('review-todo', new Ctor(...groups.todo))
    h.set('review-done', new Ctor(...groups.done))
    h.set('review-skip', new Ctor(...groups.skip))
  }

  /** The words under a point of the page (a click): the innermost marked text there, or the marked attributes of the element there. Empty when none.
   * Found by testing the point against the rectangles of the marked ranges (not by the browser's caret APIs: they do not look inside a button). */
  at(x: number, y: number, target: EventTarget | null): number[] {
    const top = this.doc.elementFromPoint(x, y)
    const hits: { index: number; size: number }[] = []
    for (const [node, spans] of this.spans) {
      if (!node.isConnected) continue
      const parent = node.parentElement
      if (top && parent && !parent.contains(top) && !top.contains(parent)) continue // something else is on top of this text there
      for (const s of spans) {
        if (s.end <= s.start || s.end > node.data.length) continue
        const range = this.doc.createRange()
        range.setStart(node, s.start)
        range.setEnd(node, s.end)
        if (Array.from(range.getClientRects()).some((r) => x >= r.left - 1 && x <= r.right + 1 && y >= r.top - 1 && y <= r.bottom + 1)) hits.push({ index: s.index, size: s.end - s.start })
      }
    }
    hits.sort((a, b) => a.size - b.size)
    if (hits[0]) return [hits[0].index]
    const el = target instanceof Element ? target.closest('[data-review-attr]') : null
    return el ? this.attributeIndexes(el) : []
  }

  /** Scroll the first place of a word into view (the "next word on this page" button); false when the word is not in the page. */
  reveal(index: number): boolean {
    for (const [node, spans] of this.spans) {
      const s = spans.find((x) => x.index === index)
      if (s && node.isConnected) {
        node.parentElement?.scrollIntoView({ block: 'center', inline: 'nearest' })
        return true
      }
    }
    const el = this.doc.querySelector(`[data-review-attr~="${index}"]`)
    if (el) {
      el.scrollIntoView({ block: 'center', inline: 'nearest' })
      return true
    }
    return false
  }
}
