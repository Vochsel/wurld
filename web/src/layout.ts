// Places nodes that have no editor position: sources at the top, each node
// below everything it reads, and siblings ordered to keep wires short.

import type { GraphDoc, NodeType } from './engine/types'

export const NODE_W = 148
export const NODE_H = 34
const GAP_X = 58
const GAP_Y = 30

function sources(doc: GraphDoc, name: string): string[] {
  const inputs = doc.nodes[name]?.inputs ?? {}
  return Object.values(inputs)
    .flatMap((wire) => (Array.isArray(wire) ? wire : [wire]))
    .filter((source) => doc.nodes[source])
}

/** Fills in `ui` for every node that lacks one. Leaves the others alone. */
export function layout(doc: GraphDoc, _types?: Map<string, NodeType>) {
  const names = Object.keys(doc.nodes)
  const missing = names.filter((name) => !doc.nodes[name].ui)
  if (!missing.length) return
  const all = missing.length === names.length

  // Depth: one more than the deepest source. Cycles are cut where they are met.
  const depth = new Map<string, number>()
  const visiting = new Set<string>()
  const depthOf = (name: string): number => {
    const known = depth.get(name)
    if (known !== undefined) return known
    if (visiting.has(name)) return 0
    visiting.add(name)
    let d = 0
    for (const source of sources(doc, name)) d = Math.max(d, depthOf(source) + 1)
    visiting.delete(name)
    depth.set(name, d)
    return d
  }
  for (const name of names) depthOf(name)

  // Pull each node down to just above its nearest reader, so short side
  // chains sit beside where they are used instead of at the top.
  const readers = new Map<string, string[]>()
  for (const name of names) for (const source of sources(doc, name)) readers.set(source, [...(readers.get(source) ?? []), name])
  const order = [...names].sort((a, b) => depth.get(b)! - depth.get(a)!)
  for (const name of order) {
    const below = readers.get(name)
    if (below?.length) depth.set(name, Math.max(depth.get(name)!, Math.min(...below.map((r) => depth.get(r)!)) - 1))
  }

  const rows: string[][] = []
  for (const name of names) (rows[depth.get(name)!] ??= []).push(name)
  for (let i = 0; i < rows.length; i++) rows[i] ??= []

  // Order rows by the average position of neighbours, a few sweeps each way.
  const slot = new Map<string, number>()
  rows.forEach((row) => row.forEach((name, i) => slot.set(name, i)))
  const sweep = (row: string[], neighbours: (name: string) => string[]) => {
    const key = new Map<string, number>()
    row.forEach((name, i) => {
      const near = neighbours(name)
      key.set(name, near.length ? near.reduce((sum, n) => sum + slot.get(n)!, 0) / near.length : i)
    })
    row.sort((a, b) => key.get(a)! - key.get(b)!)
    row.forEach((name, i) => slot.set(name, i))
  }
  for (let pass = 0; pass < 6; pass++) {
    for (let i = 1; i < rows.length; i++) sweep(rows[i], (name) => sources(doc, name))
    for (let i = rows.length - 2; i >= 0; i--) sweep(rows[i], (name) => readers.get(name) ?? [])
  }

  // Coordinates: rows centred, then nudged toward their neighbours.
  const x = new Map<string, number>()
  const step = NODE_W + GAP_X
  rows.forEach((row) => row.forEach((name, i) => x.set(name, (i - (row.length - 1) / 2) * step)))
  const relax = (row: string[], neighbours: (name: string) => string[]) => {
    const want = row.map((name) => {
      const near = neighbours(name)
      return near.length ? near.reduce((sum, n) => sum + x.get(n)!, 0) / near.length : x.get(name)!
    })
    // Keep the order and the spacing: sweep left to right, then right to left.
    const placed = [...want]
    for (let i = 1; i < placed.length; i++) placed[i] = Math.max(placed[i], placed[i - 1] + step)
    for (let i = placed.length - 2; i >= 0; i--) placed[i] = Math.min(placed[i], placed[i + 1] - step)
    for (let i = 1; i < placed.length; i++) placed[i] = Math.max(placed[i], placed[i - 1] + step)
    row.forEach((name, i) => x.set(name, placed[i]))
  }
  for (let pass = 0; pass < 8; pass++) {
    for (let i = 1; i < rows.length; i++) relax(rows[i], (name) => sources(doc, name))
    for (let i = rows.length - 2; i >= 0; i--) relax(rows[i], (name) => readers.get(name) ?? [])
  }

  // New nodes in a graph that is otherwise placed go below what exists.
  let top = 0
  if (!all) {
    for (const name of names) {
      const ui = doc.nodes[name].ui
      if (ui) top = Math.max(top, ui[1] + NODE_H + GAP_Y)
    }
  }
  for (const name of missing) {
    doc.nodes[name].ui = [Math.round(x.get(name)!), Math.round(top + depth.get(name)! * (NODE_H + GAP_Y))]
  }
}
