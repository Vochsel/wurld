// The default suits a headless runner. Use WURLD_BROWSER_GPU=1 for a Mac
// or workstation with a GPU, and CHROME to select its browser executable.
import { createRequire } from 'node:module'

let chromium
try {
  ;({ chromium } = await import('playwright'))
} catch {
  ;({ chromium } = createRequire(import.meta.url)('playwright'))
}

export const useHardware = process.env.WURLD_BROWSER_GPU === '1'

export function launchBrowser({ hardware = useHardware, autoplay = false } = {}) {
  const args = ['--ignore-gpu-blocklist']
  if (hardware) {
    args.push('--enable-gpu', '--enable-unsafe-webgpu')
    if (process.platform === 'darwin') args.push('--use-angle=metal')
  } else {
    args.push('--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader')
  }
  if (autoplay) args.push('--autoplay-policy=no-user-gesture-required')
  return chromium.launch({ executablePath: hardware ? process.env.CHROME || undefined : undefined, args })
}
