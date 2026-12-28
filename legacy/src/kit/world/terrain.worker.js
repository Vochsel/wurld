import { erosion } from './erosion.js'

const data = erosion(1024)
self.postMessage(data, [data.buffer])
self.close()
