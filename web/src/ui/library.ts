// The library browser: places to open, assets to open or drop into the graph,
// and stories to play. Search matches names, categories, tags and descriptions.

import type { LibraryEntry, LibraryStory } from '../engine/types'
import type { Store } from '../state'
import { h, tidy, set } from './dom'

export interface LibraryActions {
  openPlace(entry: LibraryEntry): void
  openAsset(entry: LibraryEntry): void
  addAsset(entry: LibraryEntry): void
  playStory(story: LibraryStory): void
  newGraph(): void
}

type Row = { kind: 'place' | 'asset'; entry: LibraryEntry } | { kind: 'story'; story: LibraryStory }

export class LibraryPanel {
  readonly element: HTMLElement
  readonly search: HTMLInputElement
  private list: HTMLElement
  private detail: HTMLElement
  private rows: Row[] = []
  private active = -1

  constructor(private store: Store, private actions: LibraryActions) {
    this.search = h('input', {
      type: 'search',
      placeholder: 'Search library…',
      spellcheck: false,
      'aria-label': 'Search the library',
      oninput: () => this.render(),
      onkeydown: (event: KeyboardEvent) => this.key(event),
    })
    this.list = h('div.lib-list', { role: 'listbox', tabIndex: 0, onkeydown: (event: KeyboardEvent) => this.key(event) })
    this.detail = h('div.lib-detail')
    this.element = h('div.library', { 'aria-label': 'Library' }, [h('div.lib-search', this.search), this.list, this.detail])
    store.on((changes) => {
      if (changes.has('library') || changes.has('title')) this.render()
    })
  }

  private matches(words: string[], ...fields: (string | string[] | undefined)[]): boolean {
    const text = fields.flat().join(' ').toLowerCase()
    return words.every((word) => text.includes(word))
  }

  render() {
    const { library } = this.store
    const words = this.search.value.toLowerCase().split(/\s+/).filter(Boolean)
    const places = library.places.filter((p) => this.matches(words, p.name, p.id, p.category, p.tags, p.description, 'place'))
    const assets = library.assets.filter((a) => this.matches(words, a.name, a.id, a.category, a.tags, a.description, 'asset'))
    const stories = library.stories.filter((s) => this.matches(words, s.title, s.id, s.places, 'story'))
    this.rows = []
    const children: HTMLElement[] = []
    const openId = this.store.doc.meta?.id
    const group = (title: string, total: number) => children.push(h('div.lib-group', [title, h('span.dim', String(total))]))
    const row = (item: Row, name: string, hint: string, open: boolean) => {
      const index = this.rows.length
      this.rows.push(item)
      children.push(
        h('div.lib-row', {
          role: 'option',
          class: `${item.kind}${open ? ' open' : ''}`,
          dataset: { index: String(index), id: item.kind === 'story' ? item.story.id : item.entry.id },
          onclick: () => this.pick(index),
          ondblclick: () => this.run(index),
        }, [h('span.lib-mark'), h('span.lib-name', name), h('span.lib-hint', hint)]),
      )
    }
    if (places.length) {
      group('Places', places.length)
      for (const entry of places) row({ kind: 'place', entry }, entry.name, entry.category, this.store.doc.kind === 'place' && entry.id === openId)
    }
    if (stories.length) {
      group('Stories', stories.length)
      for (const story of stories) row({ kind: 'story', story }, story.title, `${tidy(story.duration, 1)} s`, this.store.story?.id === story.id)
    }
    const categories = [...new Set(assets.map((a) => a.category || 'other'))].sort()
    for (const category of categories) {
      const inCategory = assets.filter((a) => (a.category || 'other') === category)
      group(`Assets · ${category}`, inCategory.length)
      for (const entry of inCategory) row({ kind: 'asset', entry }, entry.name, entry.id.split('/').pop() ?? '', this.store.doc.kind === 'asset' && entry.id === openId)
    }
    if (!children.length) {
      children.push(h('p.dim.pad', library.places.length + library.assets.length ? 'Nothing in the library matches.' : 'The library is empty.'))
    }
    set(this.list, ...children)
    this.active = Math.min(this.active, this.rows.length - 1)
    this.mark()
  }

  private mark() {
    for (const element of this.list.querySelectorAll('.lib-row')) {
      element.classList.toggle('active', Number((element as HTMLElement).dataset.index) === this.active)
    }
    const row = this.rows[this.active]
    if (!row) return set(this.detail)
    if (row.kind === 'story') {
      const { story } = row
      set(this.detail,
        h('div.lib-title', story.title),
        h('p.dim', `${story.shots} shots, ${tidy(story.duration, 1)} s at ${story.fps} fps, in ${story.places.join(', ')}`),
        h('div.lib-actions', h('button.primary', { onclick: () => this.actions.playStory(story) }, 'Open story')),
      )
      return
    }
    const { entry } = row
    set(this.detail,
      h('div.lib-title', entry.name),
      h('div.dim.mono.small', `${entry.id} · ${entry.nodes} nodes${entry.params.length ? ` · ${entry.params.length} parameters` : ''}`),
      h('p.lib-text', entry.description),
      entry.tags.length ? h('div.tags', entry.tags.map((tag) => h('span.tag', { onclick: () => this.find(tag) }, tag))) : null,
      h('div.lib-actions', row.kind === 'place'
        ? h('button.primary', { onclick: () => this.actions.openPlace(entry) }, 'Open place')
        : [
            h('button.primary', { title: 'Add a line to the script that instances this asset', onclick: () => this.actions.addAsset(entry) }, 'Add to script'),
            h('button', { title: 'Open the asset itself to edit it', onclick: () => this.actions.openAsset(entry) }, 'Open'),
          ]),
      entry.licence ? h('div.dim.small', `${entry.licence}${entry.author ? ` · ${entry.author}` : ''}`) : null,
    )
  }

  private find(text: string) {
    this.search.value = text
    this.render()
  }

  private pick(index: number) {
    this.active = index
    this.mark()
  }

  private run(index: number) {
    const row = this.rows[index]
    if (!row) return
    if (row.kind === 'story') this.actions.playStory(row.story)
    else if (row.kind === 'place') this.actions.openPlace(row.entry)
    else this.actions.addAsset(row.entry)
  }

  private key(event: KeyboardEvent) {
    if (event.key === 'ArrowDown') this.active = Math.min(this.active + 1, this.rows.length - 1)
    else if (event.key === 'ArrowUp') this.active = Math.max(this.active - 1, 0)
    else if (event.key === 'Enter') {
      if (this.active < 0 && this.rows.length) this.active = 0
      event.preventDefault()
      return this.run(this.active)
    } else if (event.key === 'Escape' && this.search.value) {
      this.search.value = ''
      this.render()
      return
    } else return
    event.preventDefault()
    this.mark()
    this.list.querySelector('.lib-row.active')?.scrollIntoView({ block: 'nearest' })
  }
}
