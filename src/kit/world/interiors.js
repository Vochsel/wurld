// Secondary joinery and fixtures for hotel rooms. Fit the detailing to the
// actual shell, including cases where a window bay replaces an entire wall.
import { of, PICS } from '../surface.js'

const brass = '#be995f|brass', graphite = '#343638|steel', chalk = '#e8dfd1'
const ash = '#c6a577|wood', walnut = '#664736|wood'
const backWall = (r, k) => !k.panes[2] && !['d','o'].includes(r.sides?.[2])
const solid = (r, k, i) => !k.panes[i] && !['d','o'].includes(r.sides?.[i]) && !(i === 0 && r.glazed)

export function ceilingStyle(r, m, z) {
  if (r.out || r.w < 8 || r.d < 6) return
  const id = m.id.slice(0,8)
  if (r.type === 'gym') {
    r.ceiling = 'linear'
    r.lampTint = '#fff1df'
    r.rail = id === '7cced6bf' ? '#243640|steel' : id === 'f247e911' ? walnut : ash
    r.band = id === '574f3d08' ? '#3a6876' : id === 'a28e3a49' ? '#ae5739' : r.accent || '#877554'
  }
  if (r.type === 'meeting') {
    r.ceiling = /shinju/i.test(z.name) ? 'folds' : 'coffer'
    r.rail = r.cladCol || of(r.wood || '#946945','wood')
    r.mural = /kyoto/i.test(z.name) ? 'field' : r.mural || 'city'
  }
  if (r.type === 'banquet') {
    r.ceiling = id === 'a28e3a49' ? 'beams' : 'folds'
    r.rail = r.ceiling === 'beams' ? '#855835|wood' : '#81614c|wood'
    r.lampTint = '#ffcd91'
    r.fabric = /sakura/i.test(z.name) ? '#874653' : r.ceiling === 'beams' ? '#79503a' : '#485367'
    r.accent = /sakura/i.test(z.name) ? '#d47c84' : r.accent
  }
}

// Kept in the same mesh as the walls. A light has an opaque housing, a
// recessed diffuser and a strip of metal visible at glancing angles.
function ceiling(k, r) {
  const { w, d, H = 3, rail, ceiling } = r
  const a = w/2, b = d/2, gym = ceiling === 'linear'
  const light = gym ? '#f4f5f6' : '#fff1cf'
  const metal = gym ? graphite : brass
  const gap = gym ? .39 : .65
  const edge = a-gap, end = b-gap
  for (const s of [-1,1]) {
    k.box(0,s*(b-gap*.5),H-.19,w-.28,gap-.14,.18,chalk)
    k.box(s*(a-gap*.5),0,H-.19,gap-.14,2*end-.01,.18,chalk)
    k.box(0,s*(end+.02),H-.21,2*edge+.07,.062,.066,metal)
    k.box(s*(edge+.02),0,H-.21,.062,2*end-.03,.066,metal)
    k.box(0,s*(end-.032),H-.173,2*edge-.12,.037,.035,light,{bag:k.glow})
    k.box(s*(edge-.032),0,H-.173,.037,2*end-.12,.035,light,{bag:k.glow})
  }
  if (gym) {
    const n = Math.max(2, Math.round((d-2)/2.8))
    for (let i=0; i<n; i++) {
      const v = ((i+.5)/n-.5)*(d-1)
      const len = (w-2.1)/3
      for (const j of [-1,0,1]) {
        k.box(len*j,v,H-.12,len-.25,.162,.09,rail)
        k.box(len*j,v,H-.135,len-.33,.079,.019,light,{bag:k.glow})
        for (const s of [-1,1]) k.box(len*j+s*(len*.5-.25),v,H-.054,.023,.071,.075,metal)
      }
    }
  } else {
    const n = Math.max(2, Math.round((w-gap*2)/3.45))
    const rows = Math.max(2, Math.round((d-gap*2)/3.7))
    const dx = 2*edge/n, dz = 2*end/rows, folds = ceiling === 'folds'
    for (let i=1; i<n; i++) {
      const u = -edge+i*dx
      k.box(u,0,H-.144,.16,2*end-.14,.15,rail)
      k.box(u,0,H-.154,.037,2*end-.16,.012,brass)
    }
    for (let i=0; i<n; i++) {
      const u = -edge+(i+.5)*dx
      for (let j=1; j<rows; j++) {
        const v = -end+j*dz
        k.box(u,v,H-.138,dx-.155,.137,.14,rail)
        k.box(u,v,H-.148,dx-.16,.037,.012,brass)
      }
      for (let j=0; j<rows; j++) {
        const v = -end+(j+.5)*dz
        if (folds) {
          for (let l=-3; l<=3; l++) {
            const h = .106-Math.abs(l)*.016
            k.box(u+dx*l*.11,v,H-h,.047,dz-.32,h,l%2 ? '#d5b999|wood' : '#e6d9c7')
          }
        }
        for (const s of [-1,1]) {
          const x = u + dx*.344*s
          k.cyl(x,v,H-.066,.076,.072,brass)
          k.cyl(x,v,H-.073,.06,.009,light,{bag:k.glow})
          // Cylinder caps face the ceiling. Use a recessed spot underneath.
          k.prop('spot',x,v,H-.116,Math.PI*.5*s,{s:.56,solid:false,a:metal})
        }
      }
    }
  }
  for (const u of [-w*.31,w*.31]) {
    const v = -end-.21, len = Math.min(w*.18,2.22)
    k.box(u,v,H-.203,len,.132,.016,'#6f6961|steel')
    for (const s of [-1,0,1]) k.box(u,v+.036*s,H-.209,len-.04,.015,.009,'#d4cfbc|steel')
  }
}

function conference(k, r) {
  const {w,d,H=3,rail} = r, a=w/2, b=d/2
  const dark = r.ceiling === 'folds'
  const L = Math.min(w-4,9)
  // Stationery sits on the leather, including the spine of each notebook.
  for (const q of k.props) {
    if (Math.abs(q.y-.785)<.001 && ['laptop','menu','book'].includes(q.name)) q.y += .006
  }
  const n = Math.floor(L/.95)
  for (let i=0; i<n; i++) for (const s of [-1,1]) {
    const u = ((i+.5)/n-.5)*L
    k.box(u,.1+s*.454,.785,.677,.459,.006,dark ? '#724e3a|leather' : '#475157|leather')
    k.pole(u+.264,.1+s*.412,.797,u+.279,.1+s*.556,.797,.005,brass)
  }
  // Recessed cable boxes with brass lips.
  for (const u of [-L*.14,L*.18]) {
    k.box(u,.1,.785,.336,.115,.006,brass)
    k.box(u,.1,.791,.304,.084,.005,graphite)
  }
  if (solid(r,k,3)) {
    k.box(-a+.196,.1,.984,.028,2.261,1.189,graphite)
    k.art(PICS.flow,-a+.229,.1,1,2.23,1.15,Math.PI/2,{frame:graphite,view:false})
    k.box(-a+.23,.1,.773,.084,1.1,.068,graphite)
    k.box(-a+.277,.1,.783,.012,1.057,.049,'#211e1e|cloth')
    for (const s of [-1,1]) k.box(-a+.196,.1+s*1.33,.658,.04,.036,1.88,'#ffe8bd',{bag:k.glow})
  }
  if (!backWall(r,k)) return
  // The central art and its frame occupy a recess above the credenza.
  const count = Math.max(2,Math.round((w-2)/.89))
  const unit = (w-2)/count
  for (let i=0; i<count; i++) {
    const u = -a+1+(i+.5)*unit
    k.box(u,b-.758,.098,unit-.009,.025,.714,rail)
    k.box(u+unit*.36,b-.781,.56,.011,.025,.175,brass)
  }
  for (const [u0,u1] of [[-a+.72,-1.04],[2.24,a-.72]]) {
    const span = u1-u0
    if (span < .48) continue
    const u = (u1+u0)/2
    k.box(u,b-.146,.85,span,.101,H-1.03,rail,{rib:.087})
    k.box(u,b-.217,2.23,span,.16,.113,rail)
    k.box(u,b-.25,2.211,span-.1,.06,.026,'#ffdfac',{bag:k.glow})
    for (const s of [-1,1]) k.box(u+s*(span*.5-.057),b-.214,.85,.022,.036,1.38,brass)
  }
  // Individual plates make contact with the pastries at the coffee station.
  for (const q of k.props.slice()) if (['muffin','croissant','fruit'].includes(q.name)) {
    k.prop('plate',q.u,q.v,.85,0,{solid:false})
    q.y = .862
  }
  if (w>=12) {
    for (const x of [a-2.13,a-2.49]) k.prop('books',x,b-.493,.85,.15*x,{solid:false})
    k.prop('table_lamp',a-3,b-.466,.85,0,{a:dark?'#d3c1a2':'#53716d'})
    k.prop('arrangement',-a+1.4,b-.492,.85,-.5,{s:.77,a:dark?'#d7bcaf':'#f8e4c8',b:graphite})
  }
}

function ballroom(k, r) {
  const {w,d,rail} = r, a=w/2, b=d/2
  const sienna = r.ceiling === 'beams'
  // The entire proscenium faces the tables, including the image on the
  // screen. A single backdrop leaves room for a walk-on behind the lectern.
  k.box(a-.282,0,.45,.098,7.99,2.403,'#352929|velvet')
  k.box(a-.407,0,2.723,.304,7.956,.089,rail)
  k.box(a-.572,0,2.739,.036,7.897,.016,brass)
  k.art(PICS[sienna?'desert':'flow'],a-.574,0,.991,4.17,1.603,-Math.PI/2,{frame:'#ebe3d3',view:false})
  k.box(a-3.261,2.4,.664,.033,.441,.737,rail,{rib:.053})
  k.pole(a-3.136,2.58,1.562,a-3.143,2.58,1.77,.009,graphite)
  k.pole(a-3.143,2.58,1.77,a-3.001,2.58,1.852,.012,graphite)
  k.pole(a-3.001,2.58,1.852,a-2.937,2.58,1.89,.021,graphite)
  for (const s of [-1,1]) {
    const v = s*3.48
    k.box(a-.657,s*2.34,.45,.149,.052,2.245,brass)
    k.box(a-.718,s*2.272,.45,.034,.042,2.208,'#ffdb9a',{bag:k.glow})
    k.prop('arrangement',a-1.28,s*3.23,.45,.85*s,{s:1.12,a:'#fcf1d6',b:brass})
    k.box(a-3.6,v,.45,.404,.449,.776,graphite)
    k.box(a-3.812,v,.504,.024,.411,.674,'#1b1a19|cloth')
    k.box(a-3.834,v,.528,.013,.046,.026,brass)
  }
  for (let i=0; i<2; i++) {
    const u = a-4.45+i*.3, h = .14*(i+1)+.03
    k.box(u,-1.39,.026,.303,1.5,h-.026,'#4a3832|carpet')
    k.box(u-.138,-1.39,h,.025,1.47,.008,brass)
  }
  for (let i=0; i<4; i++) {
    const u = -a+((i+.5)/4)*(w-4)
    if (backWall(r,k)) {
      k.box(u,b-.153,.23,(w-4)/4-.17,.082,2.408,rail)
      k.box(u,b-.201,.285,(w-4)/4-.29,.039,2.294,sienna?'#c49c75|cloth':'#d2b997|cloth')
      k.prop('sconce',u,b-.223,1.815,0,{a:brass,s:1.35})
    }
  }
  if (solid(r,k,3)) {
    const n = Math.ceil((d-1)/2.7)
    for (let i=0; i<n; i++) {
      const v = ((i+.5)/n-.5)*(d-1)
      k.art(PICS[(sienna?['desert','dunes','field']:['flow','bloom','sea'])[i%3]],-a+.17,v,1.22,1.48,.918,Math.PI/2,{frame:brass,view:false})
    }
  }
}

function fitness(k, r) {
  const {w,d,H=3,rail,band} = r, a=w/2, b=d/2
  const steel = '#717575|steel'
  const left = -a+.3, right = .401
  // A timber reveal and a narrow light border the free-weight mirror.
  k.box((left+right)/2,b-.21,2.272,right-left,.152,.088,graphite)
  k.box((left+right)/2,b-.277,2.25,right-left-.134,.035,.03,'#edf5ff',{bag:k.glow})
  if (backWall(r,k)) {
    for (const u of [left,right]) k.box(u,b-.176,.27,.044,.113,2.006,rail)
    k.box((a+.4)/2,b-.135,.183,a-.75,.09,H-.442,rail,{rib:.119})
    for (const y of [.4,2.49]) k.box((a+.4)/2,b-.19,y,a-.784,.036,.05,graphite)
  }
  if (solid(r,k,1)) {
    const width = Math.min(b-.1,5.43)
    // An open wall ladder with independent steel braces and timber rungs.
    k.box(a-.141,width/2,.21,.095,width,H-.56,rail,{rib:.092})
    for (let j=0; j<3; j++) {
      const v = width*(j+.5)/3
      for (const s of [-1,1]) {
        for (const y of [.43,2.28]) k.box(a-.258,v+.48*s,y,.176,.04,.067,steel)
        k.box(a-.342,v+.48*s,.26,.091,.045,2.18,graphite)
      }
      for (let i=0; i<10; i++) k.pole(a-.35,v-.461,.422+i*.21,a-.35,v+.461,.422+i*.21,.021,ash)
    }
  }
  // On the deeper fitness floors add a stretch zone in the otherwise
  // empty half of the room. Leave both the through route and door clear.
  if (b>=6) {
    const n = Math.min(5,Math.floor((w-3)/2.3))
    for (let i=0; i<n; i++) {
      const u = -a+2+i*1.93, v = -b*.36
      k.box(u,v,.03,.752,1.752,.01,of(i%2 ? band : '#394a4e','cloth'))
      k.pole(u-.353,v+.73,.11,u+.353,v+.73,.11,.069,'#abb6ac|cloth')
      k.box(u+.529,v+.48,.03,.161,.255,.096,'#be986e|wood')
      if (!(i%2)) k.prop('water',u+.538,v+.731,.03,0)
      k.use('stretch',u,v-.084,.04,0,{})
    }
  }
  // The runner and the machine deliberately share the same deck height.
  for (const q of k.props.slice()) if (q.name === 'treadmill') {
    for (const s of [-1,1]) k.box(q.u+.382*s,q.v,.079,.023,1.587,.044,of(band,'paint'))
  }
}

export function interiors(k, r) {
  if (!r.ceiling) return
  ceiling(k,r)
  if (r.type==='gym') fitness(k,r)
  if (r.type==='banquet') ballroom(k,r)
  if (r.type==='meeting') conference(k,r)
}
