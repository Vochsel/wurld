// Run by every host before a script: what a script must not reach is taken away.
// A script is a pure function of its text, so the graph it makes can be cached.
Math.random = () => {
  throw new Error('Math.random is not deterministic: use random(seed) from "wurld"')
}
for (const name of ['Date', 'performance', 'fetch', 'XMLHttpRequest', 'WebSocket', 'importScripts', 'indexedDB', 'caches', 'navigator', 'setTimeout', 'setInterval']) {
  try {
    Object.defineProperty(globalThis, name, {
      configurable: true,
      get() {
        throw new Error(`${name} is not available in a WURLD script: a script is a pure function of its text`)
      },
    })
  } catch {
    // Not configurable here: the native engine has none of these anyway.
  }
}
