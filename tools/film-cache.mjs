// A dolly shot and its continuations share a simulation and a view of the
// world. Only cut between groups. Preserve the outgoing images of the
// moving dissolve, so picking up at a cut does not require a warm-up run.
import { createHash } from 'node:crypto'
import { execFileSync } from 'node:child_process'
import { join, basename } from 'node:path'
import { existsSync, readdirSync, readFileSync, writeFileSync, renameSync, mkdirSync } from 'node:fs'
import { validatePackets } from './movie.mjs'

export function reels(edit) {
  const groups = []
  for (const [i, shot] of edit.entries()) {
    if (!i || !shot.continuous) groups.push({ index: i, shots: [], frames: 0 })
    const group = groups.at(-1)
    group.shots.push({ ...shot, start: group.frames })
    group.frames += shot.frames
  }
  return groups
}

function digest(file) {
  return createHash('sha256').update(readFileSync(file)).digest('hex')
}

export function filmCache(parent, settings, edit, root = 'dist') {
  // Include source assets as well as the viewer bundle. The hash is
  // content-based so an identical npm run build can resume a recording.
  const stamp = createHash('sha256').update(JSON.stringify([settings, edit]))
  for (const name of ['film.mjs', 'film-cache.mjs', 'tour.mjs'])
    stamp.update(digest(new URL(name, import.meta.url)))
  for (const name of readdirSync(root, { recursive: true, withFileTypes: true })
    .filter((f) => f.isFile())
    .map((f) => join(f.parentPath, f.name))
    .sort()) {
    stamp.update(name).update(digest(name))
  }
  const dir = join(parent, stamp.digest('hex').slice(0, 24))
  mkdirSync(dir, { recursive: true })
  const groups = reels(edit)
  const files = groups.map(({ index }) => join(dir, 'part-' + String(index).padStart(3, '0') + '.mp4'))
  function valid(i) {
    const file = files[i],
      meta = file + '.json'
    if (!existsSync(file) || !existsSync(meta)) return false
    try {
      const mark = JSON.parse(readFileSync(meta))
      return mark.video === digest(file) && mark.tail === digest(file + '.tail')
    } catch {
      return false
    }
  }
  function checkIn(i, work, overlap) {
    const file = files[i],
      group = groups[i]
    if (overlap.length !== group.shots.at(-1).blendOut) throw new Error('Incomplete dissolve at ' + file)
    const probe = JSON.parse(
      execFileSync(
        'ffprobe',
        [
          '-v',
          'error',
          '-select_streams',
          'v:0',
          '-of',
          'json',
          '-show_entries',
          'stream=time_base:packet=pts,duration,flags',
          work,
        ],
        { maxBuffer: 4096 + group.frames * 256 },
      ),
    )
    validatePackets(group.shots, probe.streams[0].time_base, probe.packets)
    // Append nothing to the video. The tail is only the small set of
    // JPEGs used as the first input of the following cross-dissolve.
    writeFileSync(work + '.tail', JSON.stringify(overlap))
    writeFileSync(work + '.json', JSON.stringify({ video: digest(work), tail: digest(work + '.tail') }))
    for (const suffix of ['', '.tail', '.json']) renameSync(work + suffix, file + suffix)
  }
  function playlist() {
    const file = join(dir, 'picture.ffconcat')
    const lines = files.map(
      (path, i) => 'file ' + basename(path) + '\nduration ' + (groups[i].frames / settings.fps).toFixed(10),
    )
    writeFileSync(file, 'ffconcat version 1.0\n' + lines.join('\n') + '\n')
    return file
  }
  const overlap = (i) => JSON.parse(readFileSync(files[i] + '.tail'))
  return { dir, groups, valid, overlap, checkIn, playlist }
}
