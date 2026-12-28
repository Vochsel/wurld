// Remix a completed tour without waiting for another WebGL render.
import { copyFileSync, mkdirSync, renameSync, rmSync } from 'node:fs'
import { execFileSync } from 'node:child_process'
import { dirname, resolve } from 'node:path'
import { soundtrack } from './sound.mjs'
import { inspectMovie } from './movie.mjs'
import { tour } from './tour.mjs'

const [source, dest] = process.argv.slice(2)
if (!source || !dest || !dest.toLowerCase().endsWith('.mp4') || resolve(source) === resolve(dest))
  throw new Error('Expected a source movie and a separate output .mp4')
const { edit } = inspectMovie(source)
const teven = edit.some((s) =>
  s.world ? s.world === 'teven' : Object.hasOwn(tour, s.key) || /^[1-9]$/.test(s.key),
)
mkdirSync(dirname(dest), { recursive: true })
const score = soundtrack(edit, { teven, audio: process.env.SFX !== '0' })
const temp = dest + '.' + process.pid + '.tmp.mp4'
try {
  execFileSync(
    'ffmpeg',
    [
      '-nostdin',
      '-v',
      'error',
      '-i',
      source,
      ...score.inputs,
      ...score.mapping,
      '-c:v',
      'copy',
      '-movflags',
      '+faststart',
      temp,
    ],
    { stdio: 'inherit' },
  )
  copyFileSync(source + '.json', temp + '.json')
  renameSync(temp, dest)
  renameSync(temp + '.json', dest + '.json')
} finally {
  score.close()
  rmSync(temp, { force: true })
  rmSync(temp + '.json', { force: true })
}
