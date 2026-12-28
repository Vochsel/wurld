// Verify an MP4 against its edit list before reusing the picture.
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { IMPACT, puttDuration } from '../src/engine/ball.js'

// When a browser disappears mid-shot, FFmpeg may be blocked reading a
// partial JPEG. SIGTERM can leave it waiting for more bytes indefinitely.
// Only discard an incomplete staging file. Finished sections stay on disk.
export function abandonEncode(encoder) {
  if (!encoder || encoder.exitCode !== null || encoder.signalCode !== null) return
  encoder.stdin?.destroy()
  encoder.kill('SIGKILL')
}

// Full-resolution and proxy encodes settle at slightly different times.
// Only allow a static frame within the take after the ball has fallen.
export function isCupHold(edit, from, to) {
  return edit.some(({ key, start, frames, rate, drop, clock }) => {
    if (key !== 'roll') return false
    const fallen = start / rate + (drop ?? IMPACT + puttDuration - clock)
    return from >= fallen - 0.0001 && to <= (start + frames) / rate + 0.0001
  })
}

export function validateEdit(edit) {
  if (!Array.isArray(edit) || !edit.length) throw new Error('Empty movie edit')
  const fps = edit[0].rate
  if (!Number.isInteger(fps) || fps < 1) throw new Error('Invalid frame rate')
  let frames = 0
  for (const shot of edit) {
    if (
      !shot.key ||
      shot.start !== frames ||
      shot.rate !== fps ||
      !Number.isInteger(shot.frames) ||
      shot.frames < 1 ||
      !Number.isFinite(shot.clock)
    )
      throw new Error('Invalid or discontinuous edit near ' + shot.key)
    frames += shot.frames
  }
  return { frames, fps, seconds: frames / fps }
}

// The MP4 index and the average frame rate can both look correct even
// with a missing presentation time and a duplicate elsewhere. B-frames
// are encoded out of order, so check presentation times, not file order.
export function validatePackets(edit, timeBase, packets) {
  const { frames, fps } = validateEdit(edit)
  const [n, d] = timeBase.split('/').map(Number)
  const ticks = d / (n * fps)
  if (!Number.isInteger(ticks) || ticks < 1) throw new Error('Invalid movie time base')
  if (packets.length !== frames) throw new Error('Frame count differs from the edit')
  const starts = new Set(edit.map((shot) => shot.start))
  const presented = new Set()
  for (const { pts, duration, flags } of packets) {
    const i = pts / ticks
    if (!Number.isInteger(i) || i < 0 || i >= frames || presented.has(i) || duration !== ticks)
      throw new Error('Invalid picture timing at frame ' + i)
    presented.add(i)
    if (starts.has(i) && !flags?.includes('K')) throw new Error('Missing keyframe at cut ' + i)
  }
}

export function inspectMovie(file) {
  if (!file) throw new Error('Expected an MP4 filename')
  const edit = JSON.parse(readFileSync(file + '.json'))
  const span = validateEdit(edit)
  const report = JSON.parse(
    execFileSync('ffprobe', [
      '-v',
      'error',
      '-show_streams',
      '-show_chapters',
      '-show_format',
      '-of',
      'json',
      file,
    ]),
  )
  const get = (type) => report.streams.find((s) => s.codec_type === type)
  const video = get('video'),
    audio = get('audio')
  if (!video) throw new Error('No video stream')
  const [n, d] = video.avg_frame_rate.split('/').map(Number)
  if (
    Number(video.nb_frames) !== span.frames ||
    n / d !== span.fps ||
    Math.abs(video.duration - span.seconds) > 0.001
  )
    throw new Error('The video timing differs from ' + file + '.json')
  return { video, audio, edit, report, ...span }
}
