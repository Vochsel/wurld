// Scripts run here, apart from the page and the engine: a script that never
// ends (a loop half typed) is stopped by ending this worker.
import { startHost } from './host'

const scope = self as unknown as DedicatedWorkerGlobalScope
const host = startHost(true)
host.then(
  () => scope.postMessage({ ready: true }),
  (error) => scope.postMessage({ ready: false, error: String(error?.message ?? error) }),
)

scope.onmessage = async (message: MessageEvent<{ id: number; entry: string; files: Record<string, string> }>) => {
  const { id, entry, files } = message.data
  try {
    scope.postMessage({ id, result: await (await host).run(entry, (path) => files[path]) })
  } catch (error) {
    scope.postMessage({ id, result: { ok: false, error: { file: entry, line: 0, column: 0, message: String((error as Error)?.message ?? error) } } })
  }
}
