// Carries the legacy viewer's sound and Earth pictures into public/, where
// the viewer loads them on demand.
//
//   public/sound/<name>.m4a, index.json   the loops the viewer plays, from
//                                         legacy/sound/*.flac (needs ffmpeg)
//   public/earth/day.jpg, clouds.jpg      the globe's textures, made smaller
//
// Both are optional: without ffmpeg or the legacy folder the viewer hides the
// sound button or the globe. Files already converted are kept (compared by
// modification time). Credits for both are in public/credits.html.
import { spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const web = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const legacy = resolve(web, '../legacy')
const fresh = (from, to) => existsSync(to) && statSync(to).mtimeMs >= statSync(from).mtimeMs

// Sound. The viewer plays the beds that follow the camera, footsteps and the
// splash; the golf strokes and the film's close foliage have no use in it yet.
const beds = ['air', 'creek', 'morning', 'grove', 'evening', 'rain', 'walk']
const shots = ['plop']
const source = join(legacy, 'sound')
const sound = join(web, 'public/sound')
const ffmpeg = spawnSync('ffmpeg', ['-version']).status === 0
if (!existsSync(join(source, 'loops.json'))) console.warn('media: legacy/sound is missing; the viewer will have no sound')
else if (!ffmpeg) console.warn('media: ffmpeg is not installed; the viewer will have no sound')
else {
  mkdirSync(sound, { recursive: true })
  let bytes = 0
  for (const name of [...beds, ...shots]) {
    const from = join(source, `${name}.flac`)
    const to = join(sound, `${name}.m4a`)
    if (!fresh(from, to)) {
      const made = spawnSync('ffmpeg', ['-v', 'error', '-y', '-i', from, '-c:a', 'aac', '-b:a', '112k', '-movflags', '+faststart', to], { stdio: 'inherit' })
      if (made.status !== 0) process.exit(made.status ?? 1)
    }
    bytes += statSync(to).size
  }
  const loops = JSON.parse(readFileSync(join(source, 'loops.json'), 'utf8'))
  const repairs = JSON.parse(readFileSync(join(source, 'repairs.json'), 'utf8'))
  const index = { format: 'm4a', loops: Object.fromEntries(beds.map((name) => [name, loops[name]])), repairs, shots }
  writeFileSync(join(sound, 'index.json'), JSON.stringify(index))
  console.log(`media: ${beds.length + shots.length} sounds (${(bytes / 1048576).toFixed(1)} MB)`)
}

// Earth: the day side and the cloud layer, at a size any phone's GPU takes.
const earth = join(web, 'public/earth')
const pictures = { day: [4096, 86], clouds: [2048, 80] }
if (!existsSync(join(legacy, 'public/earth/day.webp'))) console.warn('media: legacy/public/earth is missing; the viewer will have no globe')
else if (!ffmpeg) console.warn('media: ffmpeg is not installed; the viewer will have no globe')
else {
  mkdirSync(earth, { recursive: true })
  let bytes = 0
  for (const [name, [width, quality]] of Object.entries(pictures)) {
    const from = join(legacy, 'public/earth', `${name}.webp`)
    const to = join(earth, `${name}.jpg`)
    if (!fresh(from, to)) {
      const q = String(Math.round(2 + (100 - quality) * 0.29))
      const made = spawnSync('ffmpeg', ['-v', 'error', '-y', '-i', from, '-vf', `scale=${width}:${width / 2}:flags=lanczos`, '-q:v', q, to], { stdio: 'inherit' })
      if (made.status !== 0) process.exit(made.status ?? 1)
    }
    bytes += statSync(to).size
  }
  writeFileSync(join(earth, 'index.json'), JSON.stringify({ day: 'day.jpg', clouds: 'clouds.jpg' }))
  console.log(`media: Earth (${(bytes / 1048576).toFixed(1)} MB)`)
}
