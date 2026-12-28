import * as THREE from 'three'

// Local coordinates shared by the physical bezel and the LCD. The
// display tilts back towards the window, facing the person above it.
const deck = { y:1.264, z:.666, w:.643, h:.326, d:.068, tilt:.38 }
const bike = { y:1.253, z:.443, w:.295, h:.204, d:.041, tilt:.53 }
const panel = (machine, x, y, z) => {
  const c = Math.cos(machine.tilt), s = Math.sin(machine.tilt)
  return [x,machine.y+y*c+z*s,machine.z+y*s-z*c]
}

export function consoleCase(m, running) {
  const spec = running ? deck : bike, { w,h,d,tilt } = spec
  const part = (x,y,z,W,H,D,col,r=0) => {
    const [u,v,t] = panel(spec,x,y,z)
    m.box(u,v-H/2,t,W,H,D,col,{ r, rx:tilt })
  }
  part(0,0,0,w,h,d,'#292c30',.018)
  part(0,h*.056,d/2,w*.86,h*.742,.008,'#11161b|glaze',.006)
  part(0,-h*.38,d/2+.002,w*.193,h*.116,.009,'#17191c')
  for (const side of [-1,1]) {
    part(side*w*.051,-h*.38,d/2+.008,w*.066,h*.072,.006,side===1?'#46b391|glow':'#de6645|glow')
    for (const i of [0,1,2]) {
      part(side*w*(.186+.072*i),-h*.38,d/2+.005,w*.049,h*.052,.007,'#70777a|steel')
      part(side*w*.29,h*(.16+.065*i),-d/2-.001,w*.19,.004,.003,'#17191b')
    }
  }
  if (running) {
    for (const side of [-1,1]) {
      m.turn(side*.287,1.059,.582,[[.037,0],[.055,.103],[.057,.116],[.046,.116],[.04,.019],[0,.019]],'#222428',{n:16})
      m.leg(side*.344,.991,.485,side*.344,.991,.255,.025,.025,'#272b30',9)
      for (const z of [.74,-.79]) m.box(side*.328,.167,z,.089,.016,.071,'#35393b',{r:.006})
    }
    m.box(0,.178,.812,.71,.069,.134,'#35393c',{r:.018})
  } else {
    m.leg(0,1.075,.386,0,1.237,.47,.019,.018,'#596168|steel',12)
    for (const s of [-1,1]) {
      for (const z of [-.45,.5]) m.box(s*.245,.002,z,.061,.052,.076,'#242529',{r:.01})
      m.ring(s*.032,.3,.3,.209,.009,'#40484e|steel',{rx:0,ry:Math.PI/2,n:28})
      m.leg(s*.03,.3,.3,s*.055,.3,.3,.064,.033,'#22262a',18)
      m.leg(s*.22,1.14,.18,s*.204,1.159,.337,.021,.021,'#242428',12)
    }
    m.leg(0,.566,-.245,0,.559,-.32,.016,.019,'#202228',10)
    m.ball(0,.561,-.341,.046,.041,.034,'#913c2f|glaze')
  }
}

const tile = 256, lines = 128
const two = value => String(Math.floor(value)).padStart(2,'0')

function paint(ctx, meter, column, row) {
  const { running, value, seconds, distance } = meter
  const active = value > .12, accent = running ? '#58dfc3' : '#80bfff'
  ctx.save()
  ctx.translate(tile*column,lines*row)
  ctx.fillStyle = '#0f1b24'
  ctx.fillRect(0,0,tile,lines)
  const label = (x,y,size,text,color='#e8f6ff') => {
    ctx.fillStyle = color
    ctx.font = '600 '+size+'px Helvetica, Arial, sans-serif'
    ctx.fillText(text,x,y)
  }
  if (active) {
    label(17,22,12,running ? 'KM/H' : 'RPM',accent)
    label(17,54,29,running ? (3.6*value).toFixed(1) : String(Math.round(value)))
    label(106,22,12,'TIME',accent)
    label(106,50,21,two(seconds/60)+':'+two(seconds%60))
    label(195,22,12,running ? 'M' : 'REV',accent)
    label(195,50,21,Math.floor(distance)%10000)
  } else {
    label(16,32,12,running ? 'RUN' : 'RIDE',accent)
    label(16,60,22,'Quick start')
    ctx.fillStyle = accent
    ctx.beginPath()
    ctx.moveTo(204,26)
    ctx.lineTo(204,56)
    ctx.lineTo(230,41)
    ctx.fill()
  }
  for (let i=0; i<28; i++) {
    const level = 12+7*Math.cos(i*.56)+8*Math.sin(i*.26)+i*.54
    ctx.fillStyle = active && i < 1+(seconds%56)/2 ? accent : '#294554'
    ctx.fillRect(16+i*8,111-level,6,level)
  }
  ctx.restore()
}

// All consoles in a room share one texture and one draw. Repaint at
// display speed, only when a value actually changes and the room is seen.
export function dashboards(machines, group, plane, keep, place) {
  const canvas = document.createElement('canvas')
  const columns = Math.min(machines.length,4), rows = Math.ceil(machines.length/columns)
  canvas.width = columns*tile
  canvas.height = rows*lines
  const ctx = canvas.getContext('2d')
  const texture = keep(new THREE.CanvasTexture(canvas))
  texture.colorSpace = THREE.SRGBColorSpace
  texture.anisotropy = 4
  const positions = [], uvs = [], indices = [], state = []
  machines.forEach((p,i) => {
    const spec = p.meter.running ? deck : bike
    const matrix = place(p)
    const col = i%columns, row = Math.floor(i/columns)
    for (const y of [-1,1]) for (const x of [-1,1]) {
      const v = panel(spec,-x*spec.w*.408,(.056+y*.327)*spec.h,spec.d/2+.006)
      positions.push(...new THREE.Vector3(...v).applyMatrix4(matrix).toArray())
      uvs.push((col+.5+x*.49)/columns,1-(row+.5-y*.48)/rows)
    }
    const k = i*4
    indices.push(k,k+1,k+2,k+2,k+1,k+3)
  })
  const geometry = keep(new THREE.BufferGeometry())
  geometry.setAttribute('position',new THREE.Float32BufferAttribute(positions,3))
  geometry.setAttribute('uv',new THREE.Float32BufferAttribute(uvs,2))
  geometry.setIndex(indices)
  const material = keep(new THREE.MeshBasicMaterial({ map:texture, clippingPlanes:plane ? [plane] : null }))
  const mesh = new THREE.Mesh(geometry,material)
  mesh.name = 'Cardio displays'
  mesh.onBeforeRender = () => {
    let dirty = false
    for (let i=0;i<machines.length;i++) {
      const { meter } = machines[i]
      const tick = meter.value > .12 ? Math.floor(meter.seconds) : -1
      if (tick === state[i]) continue
      state[i] = tick
      paint(ctx,meter,i%columns,Math.floor(i/columns))
      dirty = true
    }
    if (dirty) texture.needsUpdate = true
  }
  group.add(mesh)
}
