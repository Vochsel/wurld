// The engine in a worker: requests arrive as { id, request } and are answered
// with { id, result } or { id, error }; frames and statistics arrive unasked
// as { event }.
import { EngineHost, type Request } from './host'

const scope = self as unknown as DedicatedWorkerGlobalScope
const host = new EngineHost((event) => scope.postMessage(event))

scope.onmessage = async (message: MessageEvent<{ id: number; request: Request }>) => {
  const { id, request } = message.data
  try {
    const result = await host.handle(request)
    const transfer = result instanceof Uint8Array || result instanceof Float32Array ? [result.buffer] : []
    scope.postMessage({ id, result }, transfer)
  } catch (error) {
    scope.postMessage({ id, error: String((error as Error)?.message ?? error) })
  }
}
