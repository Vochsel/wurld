import { terrainTexture } from '../film/relief.js'
import { erosion } from './erosion.js'

// The eroded height and drainage field is periodic and independent of the
// venue. Start with a small tile so zooming out works even on the first frame.
// Transfer the full field once, sharing its uniform across venue changes.
let relief
export function terrain() {
  if (relief) return relief
  relief = { value: terrainTexture(erosion(256)) }
  if (typeof Worker === 'undefined') return relief
  try {
    const worker = new Worker(new URL('./terrain.worker.js', import.meta.url), { type: 'module' })
    worker.onmessage = ({ data }) => {
      relief.value.dispose()
      relief.value = terrainTexture(data)
    }
    worker.onerror = () => worker.terminate()
  } catch {
    // Content restrictions on workers still leave the procedural preview.
  }
  return relief
}
