// The script host for this page or worker: `wurld.js` with WURLD's own maths
// (from the engine's wasm) in place of the browser's, so a script computes the
// same numbers here as in the `wurld` command.

import init, { scriptMath, scriptMathNames } from '../engine/pkg/wurld.js'
import { ScriptHost } from '../../../crates/wurld-script/js/host.js'
import harden from '../../../crates/wurld-script/js/harden.js?raw'
import wurld from '../../../crates/wurld-script/js/wurld.js?raw'

/** `locked` takes the clock, the network and `Math.random` away: only safe in a worker of its own. */
export async function startHost(locked: boolean): Promise<ScriptHost> {
  await init()
  const math: Record<string, (a: number, b: number) => number> = {}
  scriptMathNames()
    .split(' ')
    .forEach((name, op) => (math[name] = (a, b) => scriptMath(op, a, b ?? 0)))
  const host = new ScriptHost({ wurld, harden: locked ? harden : '', math })
  await host.init()
  return host
}
