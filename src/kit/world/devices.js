// Dimensions shared by the equipment and the person using it. A prop's
// local +Z is towards its operator. Heights are above the counter.
export const terminals = {
  till: { touch:true, y:.195, z:.01, angle:.36, face:.011 },
  monitor: { y:.018, z:.22, width:.376, depth:.098 },
  laptop: { y:.018, z:-.023, width:.274, depth:.099 },
}

const steel='#bcc3c7|steel', frame='#25292d', white='#d9e0df|glow'
function display(m,y,z,w,h,angle=0) {
  const c=Math.cos(angle),s=Math.sin(angle)
  // Place the panel, glass, status strip and keys in a common tilted plane.
  function layer(x,v,n,width,height,t,colour,r=0) {
    m.box(x,y+c*v+s*n-height/2,z-s*v+c*n,width,height,t,colour,{r,rx:-angle})
  }
  layer(0,0,0,w+.02,h+.02,.014,frame,.005)
  layer(0,0,.008,w,h,.002,'#637981|glow')
  layer(0,h*.421,.0095,w*.999,h*.148,.002,'#27454c')
  for (let i=0;i<3;i++) {
    layer(-w*.44+i*w*.051,h*.42,.0105,w*.028,h*.036,.001,'#eed4a1|glow')
    for (let j=0;j<4;j++) {
      const x=w*(.241*i-.11),v=h*(.233-.199*j)
      layer(x,v,.01,w*.219,h*.167,.002,i===2 && j===3 ? '#d5ae57|glow' : white)
    }
  }
  for (let j=0;j<6;j++) layer(-w*.343,h*(.242-.119*j),.01,w*(.186-j%3*.026),h*.036,.002,white)
}

function keys(m,{width,depth,y,z}) {
  for (let j=0;j<5;j++) for (let i=0;i<14;i++) {
    if (j===4 && i>3 && i<10) continue
    const space=j===4 && i===3
    const x=space ? -.5 : i-6.5
    m.box(x*width/14,y-.005,z+(j-2)*depth/5,(space?6.88:.87)*width/14,.005,.83*depth/5,'#414548',{r:0})
  }
}

export function till(m) {
  const t=terminals.till
  m.leg(0,0,0,0,.192,0,.055,.02,steel,16)
  display(m,t.y,t.z,.25,.17,t.angle)
}

export function monitor(m) {
  m.box(0,0,0,.22,.012,.16,steel)
  m.leg(0,0,0,0,.16,0,.018,.014,steel)
  display(m,.29,.01,.52,.30)
  m.box(0,0,terminals.monitor.z,.4,.014,.12,'#dddcd8',{r:.004})
  keys(m,terminals.monitor)
}

export function laptop(m) {
  m.box(0,0,0,.31,.014,.215,steel,{r:.005})
  keys(m,terminals.laptop)
  m.box(0,.014,.066,.096,.0008,.052,'#949a9c|steel',{r:0})
  display(m,.111,-.128,.289,.187,.245)
}
