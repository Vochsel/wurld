const paths = {
  sound: '<path d="M3 9h4l5-4v14l-5-4H3ZM15.5 8.7a5 5 0 0 1 0 6.6M18.4 5.8a9 9 0 0 1 0 12.4"/>',
  muted: '<path d="M3 9h4l5-4v14l-5-4H3Zm13.4.3 5.3 5.4m0-5.4-5.3 5.4"/>',
  brand:
    '<g transform="rotate(-24 12 12)"><circle cx="12" cy="12" r="10.5"/><ellipse cx="12" cy="12" rx="5" ry="10.5"/><ellipse cx="12" cy="12" rx="10.5" ry="3.8"/></g>',
  globe:
    '<circle cx="12" cy="12" r="9.5"/><path d="M2.5 12h19M4.8 5.9q7.2 3 14.4 0M4.8 18.1q7.2-3 14.4 0"/><ellipse cx="12" cy="12" rx="4.1" ry="9.5"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  up: '<path d="m6 15 6-6 6 6"/>',
  prev: '<path d="m14.5 5.5-6.5 6.5 6.5 6.5"/>',
  next: '<path d="m9.5 5.5 6.5 6.5-6.5 6.5"/>',
  play: '<path fill="currentColor" d="M6.5 4.5a1 1 0 0 1 1.5-.86l12 7.5a1 1 0 0 1 0 1.72l-12 7.5a1 1 0 0 1-1.5-.86Z"/>',
  pause: '<path stroke-width="4.3" d="M7.5 5v14m9-14v14"/>',
  pin: '<path d="M20 9.5c0 5.1-8 12.5-8 12.5S4 14.6 4 9.5a8 8 0 0 1 16 0Z"/><circle cx="12" cy="9.5" r="2.8"/>',
  flag: '<path d="M5 21V3m0 1c6.1-5 9.1 4.4 15 0v9c-5.9 4.4-8.9-5-15 0"/>',
  sun: '<circle cx="12" cy="12" r="4.4"/><path d="M12 1.5v3m0 15v3M1.5 12h3m15 0h3M4.6 4.6l2.1 2.1m10.6 10.6 2.1 2.1m0-14.8-2.1 2.1M6.7 17.3l-2.1 2.1"/>',
  horizon: '<path d="M3 20h18M1 16h22M6 16a6 6 0 1 1 12 0m-6-13v3m-9 1 2 2m16-2-2 2"/>',
  full: '<path d="M4 9V4h5m6 0h5v5M4 15v5h5m6 0h5v-5"/>',
  exit: '<path d="M9 4v5H4m11-5v5h5M9 20v-5H4m11 5v-5h5"/>',
  help: '<circle cx="12" cy="12" r="9.4"/><path d="M9.2 8.7c.3-3.5 5.7-3.5 5.7-.1 0 2.7-2.9 2.4-2.9 5m0 3.65v.02" stroke-width="2"/>',
  close: '<path d="m6 6 12 12M18 6 6 18"/>',
  check: '<path d="m4 12 5 5L20 6"/>',
  reset: '<path d="M3 9a9 9 0 1 1 1.7 9M3 4v5h5"/>',
  view: '<path d="M2 12c5-9.6 15-9.6 20 0-5 9.6-15 9.6-20 0Z"/><circle cx="12" cy="12" r="3.25"/>',
  map: '<path d="m2.5 5 6.5-2.5 6 2.5 6.5-2.5V19L15 21.5 9 19l-6.5 2.5zM9 2.5V19m6-14v16.5"/>',
  shuffle:
    '<path d="M3 6h3.2c5.9 0 5.9 12 11.8 12h3m-3-3 3 3-3 3M3 18h3.2c1.8 0 2.9-1 4.1-3M14 8.4C15.2 7 16.5 6 18 6h3m-3-3 3 3-3 3"/>',
}
export const icon = (name) =>
  `<svg class="icon i-${name}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${paths[name]}</svg>`
