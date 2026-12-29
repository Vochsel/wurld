// A worker that traces tiles of a CPU path trace. The first message names the frame; each
// later one names a tile, which is posted back as linear RGB.
import init, { Session, createPathTrace } from './pkg/wurld.js'

let trace
onmessage = async ({ data }) => {
  try {
    if (data.place) {
      await init()
      const session = new Session()
      for (const url of await (await fetch('/assets.json')).json()) session.addAsset(await (await fetch(url)).text())
      session.setGraph(await (await fetch(`/library/places/${data.place}/place.json`)).text())
      const cooked = JSON.parse(session.cookOpen(0, 24, 0, ''))
      if (!cooked.ok) throw new Error(JSON.stringify(cooked.error))
      trace = await createPathTrace(session, data.width, data.height, data.samples, '', 0, 'cpu')
      postMessage({ ready: true })
    } else {
      const rgb = trace.renderTile(data.tile)
      postMessage({ tile: data.tile, rgb }, [rgb.buffer])
    }
  } catch (error) {
    postMessage({ error: String(error?.message ?? error) })
  }
}
