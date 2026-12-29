// A full decode also catches corrupt frames that checking the MP4 header misses.
import { execFileSync, spawnSync } from 'node:child_process'
import { inspectMovie, isCupHold, validatePackets } from './movie.mjs'

const file = process.argv[2]
const { edit, frames, fps, seconds, report, video, audio } = inspectMovie(file)
function check(pass, msg) {
  if (!pass) throw new Error(msg)
}
console.log(file, video.width + '×' + video.height, fps + ' fps', frames + ' frames', seconds + ' s')
check(
  video.codec_name === 'h264' && video.pix_fmt === 'yuv420p' && video.color_space === 'bt709',
  'Unexpected picture format',
)
check(!Number(video.start_time), 'Delayed first frame')
const { packets } = JSON.parse(
  execFileSync(
    'ffprobe',
    [
      '-v',
      'error',
      '-select_streams',
      'v:0',
      '-show_entries',
      'packet=pts,duration,flags',
      '-of',
      'json',
      file,
    ],
    { maxBuffer: 1024 + frames * 256 },
  ),
)
validatePackets(edit, video.time_base, packets)
const chapters = edit.filter((s) => s.chapter)
check(report.chapters.length === chapters.length, 'Wrong chapter count')
for (const [i, shot] of chapters.entries()) {
  const chapter = report.chapters[i],
    start = i === 0 ? 0 : shot.start / fps
  const end = chapters[i + 1] ? chapters[i + 1].start / fps : seconds
  check(
    chapter.tags.title === shot.chapter &&
      Math.abs(start - chapter.start_time) < 0.0011 &&
      Math.abs(end - chapter.end_time) < 0.0011,
    'Invalid chapter ' + shot.chapter,
  )
}
console.log(edit.length + ' shots with keyframes at every cut,', chapters.length + ' chapters')
if (process.env.SFX !== '0') {
  check(
    audio?.codec_name === 'aac' && audio.channels === 2 && Number(audio.sample_rate) === 48000,
    'Expected stereo AAC at 48 kHz',
  )
  check(
    Math.abs(audio.duration - seconds) < 0.002 && Math.abs(audio.start_time) < 0.002,
    'Picture and audio durations or origins differ',
  )
} else check(!audio, 'Expected a silent render')
const filters = [
  '-vf',
  'scale=480:-2,blackdetect=d=0.36:pic_th=0.995:pix_th=0.036,freezedetect=n=-58dB:d=0.48',
]
if (audio) filters.push('-af', 'silencedetect=n=-58dB:d=1.5,ebur128=peak=true:framelog=verbose')
const proc = spawnSync(
  'ffmpeg',
  [
    '-nostdin',
    '-hide_banner',
    '-nostats',
    '-xerror',
    '-i',
    file,
    '-map',
    '0:v:0',
    '-map',
    '0:a:0?',
    ...filters,
    '-f',
    'null',
    '-',
  ],
  { stdio: ['ignore', 'ignore', 'pipe'] },
)
const log = proc.stderr?.toString() ?? ''
if (proc.error) throw proc.error
check(proc.status === 0, 'Decode failed\n' + log.slice(-1000))
const issues = []
let held
function checkHold(finish) {
  if (held == null) return
  // A locked camera holds the cup after the ball drops. Test both
  // boundaries so a freeze during the roll or across a cut still fails.
  const cup = isCupHold(edit, held, finish)
  if (cup) console.log('Still cup after the putt at ' + held + ' s for ' + (finish - held).toFixed(2) + ' s')
  else issues.push('Hold from ' + held + ' to ' + finish + ' s')
  held = undefined
}
for (const line of log.split('\n')) {
  const start = line.match(/freeze_start:\s*([\d.]+)/)
  const end = line.match(/freeze_end:\s*([\d.]+)/)
  if (start) held = Number(start[1])
  if (end) checkHold(Number(end[1]))
  const gap = line.match(/(?:black|silence)_start:\s*([\d.]+)/)
  if (gap && Number(gap[1]) > 0.05 && Number(gap[1]) < seconds - 0.52) issues.push(line)
}
checkHold(seconds)
if (audio) {
  const level = log.match(/I:\s*(-?[.\d]+) LUFS/),
    peak = log.match(/Peak:\s*(-?[.\d]+) dBFS/)
  check(level && peak, 'No audio measurements')
  console.log(audio.duration + ' s stereo, ' + level[1] + ' LUFS, ' + peak[1] + ' dB true peak')
  check(Number(peak[1]) < 0, 'Audio overload')
}
check(!issues.length, issues.join('\n'))
console.log('Decoded to the end without unexpected black frames, holds or silence.')
const drive = process.argv.includes('--drive')
const pitch = process.argv.includes('--pitch')
if (drive || pitch) {
  const { checkDrive, checkPitch } = await import('./check-drive.mjs')
  if (drive) checkDrive(file, { edit, fps, video, audio })
  if (pitch) checkPitch(file, { edit, fps, video, audio })
}
