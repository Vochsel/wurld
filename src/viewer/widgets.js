import { icon } from './icons.js'
import { skies } from '../engine/conditions.js'
import { sites } from '../worlds.js'

const circle = (id, label, name, css = '') =>
  `<button id="${id}" class="circle ${css}" aria-label="${label}" title="${label}">${icon(name)}</button>`
const panel = (name, title, body) =>
  `<section id="${name}" class="panel glass" aria-label="${title}" hidden>
    <div class="panel-head"><h2>${title}</h2>
    <button data-close aria-label="Close ${title.toLowerCase()}">${icon('close')}</button></div>
    ${body}
  </section>`

export function cardTotals(stops) {
  const par = stops.reduce((p, s) => p + s.hole.par, 0)
  const distance = stops.reduce((p, s) => p + s.metres, 0).toLocaleString('en-AU')
  return stops.length + ' holes · Par ' + par + ' · ' + distance + ' m'
}

export function widgets(W, site, { places, stops, tees, active }) {
  const course = stops.length > 0
  const lang = course ? 'Choose hole' : 'Views'
  const tools = document.getElementById('ui')
  const link = (world, seed) => {
    const url = new URL(location.href)
    for (const key of ['seed', 'hour', 'view', 'hole', 'tees', 'world', 'globe', 'fly'])
      url.searchParams.delete(key)
    url.searchParams.set('world', world.id)
    if (seed != null) url.searchParams.set('seed', seed)
    return url.pathname + url.search
  }
  const locationList = Object.values(sites)
    .map(
      (s) => `
    <a class="option" href="${link(s)}" ${site.id === s.id ? 'aria-current="page"' : ''}>
      <span>${s.name}<small>${s.region}</small></span>
      ${icon(site.id === s.id ? 'check' : 'next')}
    </a>`,
    )
    .join('')
  const generate =
    site.seed == null
      ? ''
      : `
    <a class="option shuffle" href="${link(site, Math.floor(Math.random() * 2147483647))}">
      New landscape ${icon('shuffle')}
    </a>`
  const selector = tees
    ? `<div class="tees" role="group" aria-label="Tee boxes">
    ${Object.entries(tees)
      .map(
        ([key, t]) =>
          `<button type="button" data-tees="${key}" aria-pressed="${active === key}">${t.name} tees</button>`,
      )
      .join('')}
  </div>`
    : ''
  const holes = course
    ? `${selector}
    <div id="holes">${stops
      .map(
        (s) => `<button data-view="${s.key}" aria-label="${s.name}, par ${s.hole.par}, ${s.metres} metres">
      ${s.key}<small>Par ${s.hole.par} · ${s.metres} m</small></button>`,
      )
      .join('')}
    </div>
    <p class="summary">${cardTotals(stops)}</p>`
    : ''
  const views = places
    .map((v) => `<button class="option place" data-view="${v.key}">${v.name}${icon('check')}</button>`)
    .join('')
  const map = course
    ? `
    <button id="map" class="glass" aria-label="Course map" title="Course map" aria-controls="atlas">
      <canvas id="mini" width="400" height="400"></canvas><span class="north">N</span>
      <svg id="bearing" viewBox="0 0 20 20" aria-hidden="true"><path fill="#fffcf0" stroke="#233423" stroke-width="1.35" d="m10 1 8 17-8-3-8 3Z"/></svg>
    </button>
    ${panel(
      'atlas',
      'Course map',
      `
      <div id="map-pins"><canvas id="sheet" width="920" height="920"></canvas><span class="north">N</span></div>
      <button class="option place" data-view="overview">Course overview${icon('reset')}</button>`,
    )}`
    : ''
  const help = `<dl>
      <dt>Orbit</dt><dd>Drag</dd>
      <dt>Zoom</dt><dd>Scroll or pinch</dd>
      <dt>Pan</dt><dd>Shift + drag or two fingers</dd>
      <dt>Make ripples</dt><dd>Tap nearby water</dd>
      <dt>Move</dt><dd>W A S D</dd>
      <dt>Down / up</dt><dd>Q / E</dd>
      <dt>Travel faster</dt><dd>Hold Shift</dd>
      ${course ? '<dt>Overview / holes</dt><dd>0 / 1 – 9</dd>' : ''}
      <dt>Play / pause</dt><dd>Space</dd>
      <dt>Sound on / off</dt><dd>M</dd>
      <dt>Reset view</dt><dd>R</dd>
      ${site.earth ? '<dt>Globe</dt><dd>G</dd>' : ''}
      <dt>Hide / show controls</dt><dd>H</dd>
      <dt>Close / return</dt><dd>Esc</dd>
    </dl><button id="hide" class="option">Hide controls <small>Tap scene to show</small></button>
    <a class="option"  href="./credits.html" target="_blank" rel="noopener">Sources and credits ${icon('next')}</a>`
  tools.innerHTML = `
    <div id="hud">
      <div id="bar">
        <button id="brand" aria-controls="worlds" aria-label="Choose world" title="Choose world">${icon('brand')}<span>wurld</span>${icon('down')}</button>
        <div class="right">
          ${site.earth ? `<button id="globe" class="pill glass ground" aria-label="Globe" title="Globe (G)">${icon('globe')}<span>Globe</span></button>` : ''}
          <button id="clock" class="pill glass ground" aria-controls="day" aria-label="Time and weather" title="Time and weather">${icon('sun')}<time></time>${icon('down')}</button>
          ${circle('sound', 'Environmental sound', 'muted', 'glass')}
          ${circle('full', 'Enter fullscreen', 'full', 'glass')}
          ${circle('help', 'Controls', 'help', 'glass')}
        </div>
      </div>
      <div id="place" class="ground">
        <div class="eyebrow">${icon('pin')}<span id="region"></span></div>
        <div id="heading"><h1></h1><span id="facts"></span></div>
        <div id="actions">
          <button id="fly" class="pill primary">${icon('play')}<span></span></button>
          <button id="choose" class="pill glass" aria-controls="chooser">${icon(course ? 'flag' : 'view')}${lang}${icon('up')}</button>
          <div id="arrows" hidden>${circle('prev', 'Previous hole', 'prev', 'glass')}${circle('next', 'Next hole', 'next', 'glass')}</div>
          ${circle('reset', 'Reset view', 'reset', 'glass')}
        </div>
      </div>
      <div id="transport" class="glass ground" hidden>
        ${circle('toggle', 'Pause', 'pause', 'primary')}
        <div id="playline"><div><span id="playing"></span><span id="counter"></span></div>
          <input id="seek" aria-label="Flythrough position" type="range" min="0" max="1000" step="1" value="0">
        </div>
        ${circle('skip', 'Next hole', 'next')}${circle('end', 'End flythrough', 'close')}
      </div>
      <aside id="chart" class="ground">${map}</aside>
      <div id="space" hidden>
        <p class="eyebrow" id="distance"></p>
        <button id="back" class="pill primary">${icon('pin')}Return to ${site.name}</button>
        <button id="finish" class="pill glass">Skip flight ${icon('next')}</button>
      </div>
      <button id="marker" class="glass" hidden>${site.name}</button>
      <a id="credits" href="./credits.html" target="_blank" rel="noopener">${site.earth ? '© OpenStreetMap contributors · ' : ''}Credits</a>
      ${panel('worlds', 'Worlds', locationList + generate)}
      ${panel(
        'day',
        'Time and weather',
        `
        <output for="hour"></output>
        <input id="hour" aria-label="Local time" type="range" step="1">
        <div id="times"><button>Morning</button><button>Midday</button><button>Evening</button></div>
        <div class="conditions">
          <label>Date<input id="calendar" type="date" min="1900-01-01" max="2100-12-31" required></label>
          <label>Weather<select id="weather">
            ${Object.entries(skies)
              .map(([key, sky]) => `<option value="${key}">${sky.label}</option>`)
              .join('')}
          </select></label>
          <small id="conditions" title="Simulated conditions"><span id="wind"></span><span id="rain"></span></small>
        </div>`,
      )}
      ${panel('guide', 'Controls', help)}
      ${panel('chooser', lang, holes + '<div class="places">' + views + '</div>')}
      <div id="notice" class="glass" role="status" hidden></div>
    </div>
    <button id="restore" aria-label="Show controls" title="Show controls (H)" class="circle glass" hidden>${icon('view')}</button>
  `
  document.getElementById('help').setAttribute('aria-controls', 'guide')
  return tools
}
