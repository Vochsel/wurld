// Assemble completed shots without another video encode. Each take must
// have the expected frame count, dimensions, cadence and YUV colour tags.
import { spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, renameSync, statfsSync, statSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { fps, shots, shortCut } from './teven-edit.mjs'
import { mix } from './teven-mix.mjs'

const root = fileURLToPath(new URL('../../', import.meta.url))
const dir = resolve(process.env.REEL_DIR || join(root, '.cache/teven-reel/film'))
const args = process.argv.slice(2)
const short = args[0] === '--short'
if (short) args.shift()
const last = process.env.THROUGH
if (last && short) throw Error('A review cut and the short are different edits')
const index = last ? shots.findIndex(s => s.id === last) : shots.length - 1
if (index < 0) throw Error('Unknown last shot: ' + last)
const takes = shots.slice(0, index + 1)
const name = last ? 'teven-preview-' + last + '.mp4' : short ? 'teven-wurld-x.mp4' : 'teven-wurld-2k.mp4'
const target = resolve(args[0] || join(root, 'shots', name))
if (existsSync(target)) throw Error('Keeping ' + target + '. Choose another file name.')
const tmp = target + '.part.mp4'
mkdirSync(dirname(target), { recursive: true })
const notes = [
  'Independent reconstruction by WURLD. Rendered with the Rust WebGPU viewport.',
  'Map geometry © OpenStreetMap contributors, ODbL https://osm.org/copyright.',
  'Adapted elevation © Commonwealth of Australia (Geoscience Australia) with Terrarium terrain tiles.',
  'Canopy © Meta and WRI 2024 from imagery © 2016 Maxar. Land cover © ESA WorldCover 2021.',
  'CC BY 4.0 https://creativecommons.org/licenses/by/4.0/.',
  'Characters built with MakeHuman community assets and Microsoft Rocketbox rigs.',
  'Motion capture from the CMU Graphics Lab, mocap.cs.cmu.edu, NSF EIA-0196217.',
  'Original sound effects created with Sound.',
].join(' ')
function run(cmd, args) {
  const job = spawnSync(cmd, args, { cwd: dir, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] })
  if (job.error || job.status !== 0) throw job.error || Error(cmd + ' failed')
  return job.stdout
}
function check(path, frames, master = false) {
  const { streams, chapters } = JSON.parse(run('ffprobe', ['-v', 'error', '-show_streams', '-show_chapters', '-of', 'json', path]))
  const vid = streams.find(s => s.codec_type === 'video')
  if (vid?.codec_name !== 'h264' || +vid.nb_frames !== frames || vid.avg_frame_rate !== fps + '/1' ||
      vid.pix_fmt !== 'yuv420p' || vid.color_space !== 'bt709' || Math.abs(vid.duration * fps - frames) > .01)
    throw Error('Unexpected frame format or duration: ' + path)
  if (master && (vid.color_primaries !== 'bt709' || vid.color_transfer !== 'bt709' || vid.color_range !== 'tv'))
    throw Error('Expected limited-range BT.709 output: ' + path)
  if (master) {
    const markers = short ? [] : takes
    if (chapters.length !== markers.length || markers.some((s, i) =>
      chapters[i].tags?.title !== s.title || Math.abs(chapters[i].start_time * fps - s.offset) > .04 ||
      Math.abs(chapters[i].end_time * fps - s.offset - s.frames) > .04)) throw Error('Check chapter markers')
  }
  return { size: vid.width + 'x' + vid.height, sound: streams.find(s => s.codec_type === 'audio') }
}

function closingTitle() {
  // Type over the final pullback. The full-length master stays clean.
  const face = (name, family) => {
    const file = '/System/Library/Fonts/' + name + '.ttc'
    return existsSync(file) ? 'fontfile=' + file : 'font=' + family
  }
  const common = ":fontcolor=0xFAF8EF:shadowcolor=black@0.4:shadowx=1:shadowy=2:alpha='clip((t-27.18)/0.41,0,1)*clip((29.95-t)/0.74,0,1)'"
  return [
    "drawtext=" + face('Palatino', 'serif') + ":text='Teven':fontsize=108:x=124:y=780" + common,
    "drawtext=" + face('HelveticaNeue', 'sans') + ":text='R E N D E R E D   I N   W U R L D':fontsize=25:x=131:y=913" + common,
  ]
}

function shareVideo(intervals) {
  const select = intervals.map(r => 'between(n,' + r.start + ',' + (r.end - 1) + ')').join('+')
  const filters = [
    "select='" + select + "'", 'setpts=N/(' + fps + '*TB)',
    'scale=1920:1080:flags=lanczos', ...closingTitle(), 'format=yuv420p',
  ]
  // Give the last selected frame a full tick. A select filter alone
  // leaves the muxer free to report a variable rate at the end.
  return ['-vf', filters.join(','), '-r', String(fps), '-fps_mode', 'cfr', '-video_track_timescale', '90000',
    '-c:v', 'libx264', '-threads', '3', '-profile:v', 'high',
    '-level:v', '4.1', '-preset', 'fast', '-crf', '17', '-maxrate', '25M', '-bufsize', '42M']
}

let bytes = 0, frames = 0
const sizes = new Set()
const list = []
for (const s of takes) {
  const name = s.id + '.mp4'
  sizes.add(check(name, s.frames).size)
  bytes += statSync(join(dir, name)).size
  frames += s.frames
  list.push('file ' + name)
}
if (sizes.size !== 1) throw Error('Shot dimensions differ')
const fs = statfsSync(dirname(target))
if (fs.bavail * fs.bsize < (short ? 100_000_000 : bytes) + 60 * 1024 * 1024) throw Error('Insufficient free space for master')
writeFileSync(join(dir, 'takes.ffconcat'), list.join('\n') + '\n')
const intervals = short ? shortCut() : undefined
if (short) frames = intervals.reduce((n, r) => n + r.end - r.start, 0)
const track = short ? 'short.flac' : 'mix.flac'
mix(join(dir, track), intervals)
// QuickTime chapter markers follow frame offsets. The social edit has
// different cuts and carries just a picture and the stereo track.
const markers = []
if (!short) {
  const entries = takes.map(s => [
    '[CHAPTER]', 'TIMEBASE=1/' + fps, 'START=' + s.offset, 'END=' + (s.offset + s.frames), 'title=' + s.title,
  ].join('\n'))
  writeFileSync(join(dir, 'chapters.ffmeta'), ';FFMETADATA1\n' + entries.join('\n') + '\n')
  markers.push('-f', 'ffmetadata', '-i', 'chapters.ffmeta', '-map_chapters', '2')
}
const video = short ? shareVideo(intervals) : ['-c:v', 'copy']
const duration = frames / fps
const audio = last ? 'afade=t=out:st=' + (duration - .6) + ':d=0.6' : 'anull'
run('ffmpeg', ['-nostdin', '-v', 'error', '-y', '-threads', '2', '-filter_threads', '2', '-f', 'concat', '-safe', '1', '-i', 'takes.ffconcat',
  '-i', track, ...markers, '-t', String(duration), '-map', '0:v:0', '-map', '1:a:0', ...video, '-af', audio,
  // A raw RGBA input can leave the H.264 headers with only the matrix
  // tagged. Write the same SDR signal description to the stream and MP4.
  '-bsf:v', 'h264_metadata=colour_primaries=1:transfer_characteristics=1:matrix_coefficients=1:video_full_range_flag=0',
  '-color_primaries:v', 'bt709', '-color_trc:v', 'bt709', '-colorspace:v', 'bt709',
  '-c:a', 'aac', '-ar', '48000', '-b:a', '256k', '-movflags', '+faststart+write_colr', '-metadata', 'artist=WURLD',
  '-metadata', 'title=Teven Golf Course', '-metadata', 'comment=' + notes, tmp])
const { size, sound } = check(tmp, frames, true)
if (sound?.codec_name !== 'aac' || +sound.sample_rate !== 48000 || sound.channels !== 2 ||
    Math.abs(sound.duration - duration) > 1 / fps) throw Error('Check soundtrack')
if (short && (size !== '1920x1080' || statSync(tmp).size >= 512_000_000)) throw Error('Check share format')
renameSync(tmp, target)
console.log(target, size, frames, 'frames', duration, 'seconds', statSync(target).size, 'bytes')
