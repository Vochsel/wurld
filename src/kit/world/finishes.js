// Interpret zones that use a map-derived floor plan. Related rooms share a
// material family, with different joinery and lighting for different uses.
// These choices are illustrative. The measured shells remain untouched.
const walnut = '#583924|wood', oak = '#b48c60|wood', bronze = '#a57945|brass'
const ivory = '#ede1cc|marble', dark = '#282525|steel'
const panels = [, 'panel', , 'panel'], battens = [, 'batten', , 'batten']
const oakRoom = {
  floor: '#b99167', plank: .165, walls: '#e6dfcf', wood: oak, face: '#b78355|wood',
  seat: '#4c6558', seat2: '#cda86d', sofa: '#738571', accent: '#749481', top: ivory,
  bench: '#37594e|leather', chairs: 'chair_pad', lamp: 'globe', legs: walnut,
  art: ['field','palm','dunes'], lights: bronze, staff: '#3c5149',
}
const club = {
  floor: '#835a39|parquet', plank: 0, wood: walnut, top: '#b29a7f|marble', tone: '#6e4b35|wood',
  walls: '#a79072', clad: panels, cladCol: walnut, bench: '#59342a|leather', banks: 'button',
  seat: '#88462f', seat2: '#b98856', sofa: '#482b1e|leather', stool: 'stool_back',
  face: '#694132|wood', lamp: 'dome', legs: walnut, lights: bronze, chairs: 'chair_tub',
  rug: '#7a5140', rugEdge: '#bea474', napkin: '#ded0b6', art: ['field','flow','city'], lampTint: '#ffc88d',
}
const garden = {
  ...oakRoom, floor: '#c7b89c|terrazzo', plank: 0, walls: '#f1ecd9', lamp: 'wicker',
  lights: '#a57f4f', face: '#588070|tile', bench: '#809263|velvet', seat: '#786143',
  chairs: 'chair_cafe', art2: ['palm','field','sea'], beams: '#f1ead6',
}
const stone = {
  ...oakRoom, floor: '#bab6ae|slab', plank: .8, walls: '#ded6cc', desk: '#846547',
  feature: '#a28359', wood: '#725038|wood', rug: '#8f9481', rugEdge: '#666c5b',
  seat: '#355560', seat2: '#a09173', sofa: '#b6b29c', arms: 'arm_open', lamp: 'drum',
  lights: '#f1dcc0', chairs: 'chair_shell', legs: bronze, art: ['sea','contour','dunes'],
}
const linen = {
  ...stone, floor: '#b8a789|terrazzo', plank: 0, wood: '#65503c|wood', walls: '#d9cdb7',
  feature: walnut, seat: '#454853', seat2: '#986957', bench: '#41444d|cloth',
  sofa: '#71584b|cloth', desk: '#887567|marble', top: '#efe5d4|marble', rug: '#89808c',
  rugEdge: '#706978', accent: '#965347', arms: 'arm_wing',
  scatter: ['#ad7661','#d6c8bb'], lights: '#f9e3bd', lampTint: '#ffdaa5',
}

function osaka(name) {
  if (/myplace/i.test(name)) return { ...linen, type: 'bar', lamp: 'globe', seat: '#996442', stool: 'stool_back', lights: bronze, face: '#90664c|wood', clad: panels, cladCol: walnut }
  if (/35th|sakura/i.test(name)) return { ...linen, type: 'banquet', floor: '#857585|carpet', sides: /35th/.test(name) ? 'ggwg' : 'gwww', clad: panels, cladCol: walnut }
  if (/kyoto|shinju/i.test(name)) return { ...linen, type: 'meeting', clad: battens, cladCol: /kyoto/i.test(name) ? oak : walnut, floor: /kyoto/i.test(name) ? '#787b83|carpet' : '#645962|carpet' }
  if (/public area.*lift/i.test(name)) return { ...linen, type: 'lounge', floor: '#958678|carpet' }
  if (/centrum|kawaume/i.test(name)) return { ...club, type: 'restaurant', linen: true, chairs: 'chair_pad', cellar: true, seat: '#513432', lights: bronze }
  if (/folk kitchen/i.test(name)) return { ...oakRoom, seat: '#314d63', bench: '#aa674c', walls: '#ccbeac', clad: battens, cladCol: oak, lamp: 'drum', lights: '#f4e8da' }
  if (/executive/i.test(name)) return { ...linen, buffet: true, floor: '#8b7769|carpet', walls: '#d7cabd', hang: 'globe' }
  return { ...linen, clad: battens, cladCol: walnut, hang: 'globe' }
}

function shell(name) {
  if (/clocktower/i.test(name)) return {
    ...club, type: 'bar', walls: '#835a36|wood', clad: battens, cladCol: walnut,
    face: '#93613e|wood', seat: '#6b4132', lamp: 'globe', lights: bronze, dial: true,
  }
  if (/sky bar/i.test(name)) return {
    ...garden, walls: '#ece1cc', beams: '#7d5537', seat: /new/i.test(name) ? '#877057' : '#31635b',
    bench: '#4c6e5f', sofa: '#dbcbac|cloth', lights: '#ba916c', lamp: 'wicker',
    rug: '#d9c09a', stool: 'stool_back', sides: 'ggwg',
  }
  if (/menzies/i.test(name)) return { ...club, lamp: 'cone', seat: '#284d41', sofa: '#6e4533|leather', face: '#365748|tile', top: ivory }
  return { ...club, seat: '#a36445', walls: '#d9c39f', lamp: 'drum', lights: '#ffe8c0', kitchen: false, linen: true }
}

// Keep the white tile, open stock and black chairs across the four Blow
// Bar salons. Vary metals, joinery, lighting and planting for each shell.
const salons = {
  '7b6df8e1': {
    floor:'#cab596|terrazzo', plank:0, seat:'#232329', bench:'#785a50|leather',
    lamp:'globe', lights:bronze, top:'#e3d5c3|marble', shelf:'#72503a|wood',
    frame2:bronze, accent:'#bd8175', lampTint:'#ffe0c0',
  },
  '85d74c02': {
    floor:'#b18d6a', plank:.121, bench:'#454548|leather', lamp:'cone', lights:dark,
    accent:'#9bac9b', desk:'#e9e7df', top:'#393934|terrazzo', shelf:'#333536|steel', lampTint:'#fff0df',
  },
  '9b26edc8': {
    floor:'#c8a074|parquet', plank:0, bench:'#774938|leather', lamp:'dome', lights:dark,
    top:'#332c26|marble', frame2:'#48352a|steel', shelf:walnut, accent:'#d2ad66', lampTint:'#ffdbb1',
  },
  '5912456c': {
    floor:'#dfc597', plank:.183, bench:'#58796e|cloth', lamp:'drop', lights:bronze,
    top:'#dfd9c9|terrazzo', shelf:oak, seat:'#292927', accent:'#bf867a', lampTint:'#ffe8c9',
  },
}

export function finishes(r, m, zone) {
  const id = m.id.slice(0,8), name = zone.name || ''
  if (r.type === 'salon') {
    Object.assign(r,salons[id],{ seed:parseInt(id.slice(0,4),16) })
    if (salons[id]) r.wordmark = 'BLOW BAR CO'
    if (id==='4f47a018') r.wordmark = 'TONI&GUY'
    return
  }
  if (r.type === 'spa') {
    r.lampTint = r.w < 15 ? '#ffe0bb' : '#ffca93'
    r.staff = r.w < 15 ? '#526862' : '#805842'
    return
  }
  if (r.out || !r.note) return
  const base = [oakRoom, club, stone, garden][parseInt(m.id.slice(0,6),16) % 4]
  let palette = base
  if (id === '61801528') palette = shell(name)
  if (id === 'f247e911') palette = osaka(name)
  if (id === '53089cf4') palette = { ...garden, floor: '#966643|parquet', lamp: 'drop', lights: ivory, bench: '#45634d|velvet', wood: walnut, linen: true }
  if (id === '54249787') palette = { ...stone, feature: oak, sofa: '#7c8468', seat: '#89734c', scatter: ['#7b8567','#856236'], hang: 'globe', buffet: r.type === 'lounge', clad: panels, cladCol: oak }
  if (id === '6b4b5084') palette = /teddy/i.test(name) ?
    { ...club, type: 'bar', floor: '#926549', plank: .15, walls: '#dac6ac', lamp: 'drop', beams: walnut, lights: ivory, seat: '#5b6554', face: '#784636|wood' } :
    { ...oakRoom, walls: '#b48263|brick', stool: 'stool_back', face: '#495b51|tile', lamp: 'cone', lights: dark }
  if (id === 'a894a74f') palette = {
    ...club, walls: '#ceaa7d|sandstone', tone: '#ad865b|sandstone', beams: '#4e3322',
    floor: '#935932', plank: .14, chairs: 'chair_pad', cellar: true, lamp: 'cone',
    bench: '#723e31', seat: '#61382e', seat2: '#815037', lights: dark, linen: true,
  }
  if (id === 'e3dbbc1d') palette = {
    ...oakRoom, walls: '#f8f5ed', floor: '#bf9364', seat: '#b67641', seat2: '#995b2f',
    bench: '#b57139|leather', kitchen: false, banks: 'plain', face: '#336876|tile',
    legs: dark, stool: 'stool_back', lights: '#2c5641|steel', lamp: 'dome', art2: ['surf','sea','poster'],
  }
  if (r.type === 'gym') palette = { ...palette, floor: '#6c6c6b|concrete', plank: 0, walls: '#cec6b9', clad: null, beams: null }
  Object.assign(r,palette)
}
