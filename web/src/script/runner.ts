// Evaluates scripts for the studio. Normally in a worker that is ended and
// replaced if a script runs too long; on the main thread (`?inline`) where a
// worker cannot be used, without that protection.

import type { ScriptHost, ScriptOutcome } from '../../../crates/wurld-script/js/host.js'

export type { ScriptOutcome }

const LIMIT_MS = 4000

export class ScriptRunner {
  private worker: Worker | null = null
  private ready: Promise<void> | null = null
  private inlineHost: Promise<ScriptHost> | null = null
  private next = 1
  private waiting = new Map<number, (outcome: ScriptOutcome) => void>()

  constructor(private inline: boolean) {}

  private start() {
    const worker = new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' })
    this.worker = worker
    this.ready = new Promise((resolve, reject) => {
      worker.onmessage = (message) => {
        const data = message.data
        if ('ready' in data) return data.ready ? resolve() : reject(new Error(data.error))
        this.waiting.get(data.id)?.(data.result)
        this.waiting.delete(data.id)
      }
      worker.onerror = (error) => reject(new Error(error.message || 'the script worker failed'))
    })
  }

  /** Evaluates `entry` from `files` (script texts by path). Never rejects: a failure is an outcome. */
  async run(entry: string, files: Record<string, string>): Promise<ScriptOutcome> {
    const fail = (message: string): ScriptOutcome => ({ ok: false, error: { file: entry, line: 0, column: 0, message } })
    try {
      if (this.inline) {
        this.inlineHost ??= import('./host').then((module) => module.startHost(false))
        return await (await this.inlineHost).run(entry, (path) => files[path])
      }
      if (!this.worker) this.start()
      await this.ready
      const worker = this.worker!
      const id = this.next++
      return await new Promise<ScriptOutcome>((resolve) => {
        const timer = setTimeout(() => {
          // Still running: end it, and start afresh for the next script.
          worker.terminate()
          if (this.worker === worker) this.worker = null
          for (const [, done] of this.waiting) done(fail(`the script did not finish in ${LIMIT_MS / 1000} s: is there a loop that never ends?`))
          this.waiting.clear()
        }, LIMIT_MS)
        this.waiting.set(id, (outcome) => {
          clearTimeout(timer)
          resolve(outcome)
        })
        worker.postMessage({ id, entry, files })
      })
    } catch (error) {
      this.worker?.terminate()
      this.worker = null
      return fail(`scripts cannot run here: ${(error as Error).message ?? error}`)
    }
  }
}
