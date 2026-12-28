// The picture is measured in frames. Convert precisely once, here, when
// crossing from the render clock to the sample clock and chapter marks.
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { execFileSync } from 'node:child_process'
import { join } from 'node:path'
import { tmpdir } from 'node:os'
import { fileURLToPath } from 'node:url'

const script = fileURLToPath(new URL('./soundtrack.py', import.meta.url))
const text = (s) =>
  String(s)
    .replace(/[;#=\\]/g, '\\$&')
    .replace(/[\r\n]/g, ' ')

export function metadata(edit, teven = true, audio = true) {
  const last = edit.at(-1)
  const chapters = edit.filter((s) => s.chapter)
  const frames = last.start + last.frames
  const note = [
    '3D course reconstruction by Wurld.',
    'Adapted terrain © Commonwealth of Australia, Geoscience Australia. Canopy © Meta and WRI 2024 from imagery © 2016 Maxar. Land cover © ESA WorldCover 2021. Clouds © Solar System Scope. CC BY 4.0 https://creativecommons.org/licenses/by/4.0/',
    'Map © OpenStreetMap contributors, ODbL https://osm.org/copyright',
    'NASA Earth Observatory, GEBCO. Contains modified Copernicus Sentinel data 2021 and 2024. Elevation produced using Copernicus WorldDEM-30 © DLR e.V. 2010–2014 and © Airbus Defence and Space GmbH 2014–2018, provided under COPERNICUS by the European Union and ESA. All rights reserved.',
    'Characters built with MakeHuman community assets and Microsoft Rocketbox rigs. Motion capture from the CMU Graphics Lab, mocap.cs.cmu.edu, NSF EIA-0196217. Golf and walking motion adapted from Adobe Mixamo.',
    ...(audio ? ['Original sound effects created with Sound.'] : []),
  ].join(' ')
  const tags = [';FFMETADATA1', 'title=' + (teven ? 'Teven Golf Course' : 'Wurld'), 'artist=Wurld']
  if (teven) tags.push('comment=' + text(note))
  for (const [i, c] of chapters.entries()) {
    tags.push(
      '[CHAPTER]',
      'TIMEBASE=1/' + c.rate,
      'START=' + (i ? c.start : 0),
      'END=' + (chapters[i + 1]?.start ?? frames),
      'title=' + text(c.chapter),
    )
  }
  return tags.join('\n') + '\n'
}

export function soundtrack(edit, { teven = true, audio = true } = {}) {
  const folder = mkdtempSync(join(tmpdir(), 'wurld-score-'))
  const file = join(folder, 'edit.json'),
    wav = join(folder, 'mix.wav'),
    chapters = join(folder, 'chapters.txt')
  const close = () => rmSync(folder, { force: true, recursive: true })
  try {
    writeFileSync(chapters, metadata(edit, teven, audio))
    if (!audio)
      return {
        inputs: ['-f', 'ffmetadata', '-i', chapters],
        mapping: ['-map', '0:v:0', '-map_metadata', '1', '-map_chapters', '1', '-an'],
        close,
      }
    writeFileSync(file, JSON.stringify(edit))
    execFileSync('uv', ['run', '--quiet', script, file, wav], {
      env: { ...process.env, OPENBLAS_NUM_THREADS: '1' },
      stdio: 'inherit',
    })
    return {
      inputs: ['-i', wav, '-f', 'ffmetadata', '-i', chapters],
      mapping: [
        '-map',
        '0:v:0',
        '-map',
        '1:a:0',
        '-map_metadata',
        '2',
        '-map_chapters',
        '2',
        '-c:a',
        'aac',
        '-b:a',
        '288k',
        '-ar',
        '48000',
      ],
      close,
    }
  } catch (error) {
    close()
    throw error
  }
}
