import { Quaternion, Vector3, Euler } from 'three'
import { terminals } from '../world/devices.js'

// Resolve the device in the operator's coordinate system once, when a
// room opens. Don't type on a neighbouring laptop, or through its back.
export function workstations(places, props) {
  const screens=props.filter(p=>Object.hasOwn(terminals,p.name))
  for (const q of places) {
    if (q.stand && q.use!=='till') continue
    const c=Math.cos(q.r),s=Math.sin(q.r)
    let score=Infinity
    for (const p of screens) {
      const t=terminals[p.name]
      if ((t.touch && !q.stand) || Math.cos(p.r-q.r)>-.94) continue
      const x=(p.u-q.u)*c+(p.v-q.v)*s
      const z=(p.u-q.u)*s-(p.v-q.v)*c-t.z*p.s[2]
      const y=p.y-q.y+t.y*p.s[1]
      const cost=Math.abs(x)+Math.abs(z-.5)
      if (cost>=score || Math.abs(x)>.31 || z<.19 || z>.81 ||
          Math.abs(y-(q.stand?1.14:.74))>.236) continue
      score=cost
      q.device={ x,y,z,model:t,scale:p.s[0] }
    }
  }
}

const turn=(x,y,z)=>new Quaternion().setFromEuler(new Euler(x,y,z,'YXZ'))
const palm=new Quaternion(.70710678,0,.70710678,0)
const clamp=x=>Math.max(0,Math.min(1,x))
// Follow the index chain back to the wrist. Coordinates are in rig space
// until the last step, so varying the person's breadth won't move the key.
function touch(q,grip,side,x,y,z,T,size,width) {
  const j=side>0 ? 20 : 30
  const offset=new Vector3(.0455,0,0).applyQuaternion(grip[4])
    .add(new Vector3().fromArray(T,(j+1)*3)).applyQuaternion(grip[3])
    .add(new Vector3().fromArray(T,j*3)).applyQuaternion(grip[0])
  q[side>0?'L':'R']=[x/width-offset.x*size,y-offset.y*size,z/width-offset.z*size]
  q.grips[side>0?15:25]=grip
}

export function operate(device, time, size, width, T, pull=0) {
  const {x,y,z,model,scale}=device
  const active=clamp(.8+1.57*Math.sin(time*1.38+.45*Math.sin(time*2.8)))
  const short=clamp((.567-size*(T[78]+T[81]))/.11)
  const bow=.053+clamp((z+pull-.335)*2.63)*(.204+.207*short)+
    (model.touch ? 0 : .13*short*clamp((z-.39)*12))
  const job={grips:{},forward:true,look:.51*x, nod:.15+.131*active-.36*bow,bow}
  if (model.touch) {
    const d=x>.06 ? 1 : -1
    const down=active*clamp(.71+.85*Math.sin(time*7.36))
    const travel=model.face+.0009+.062*(1-down)
    const a=model.angle, row=.048*Math.sin(time*1.235)
    const target=x+scale*(.047*Math.sin(time*2.71)-.018)
    const grip=[turn(.058,-d*.139,.077*d).multiply(palm),
      turn(0,-d*.47,.66),turn(0,d*.24,.56),turn(0,0,.045),turn(0,0,.12),
      turn(0,0,1.06),turn(0,0,1.21)]
    touch(job,grip,d,target,y+row*Math.cos(a)+travel*Math.sin(a),
      z+row*Math.sin(a)-travel*Math.cos(a),T,size,width)
    return job
  }
  for (const d of [-1,1]) {
    const down=active*clamp(.63+.64*Math.sin(time*13.6+d*1.73+.24*Math.cos(time*6.81)))
    const grip=[turn(-.071,-.12*d,0).multiply(palm),
      turn(0,-d*.4,.184),turn(0,d*.12,.32),turn(0,0,.38+down*.069),turn(0,0,.66),
      turn(0,0,.164+.031*(1-down)),turn(0,0,.34)]
    const key=x+model.width*scale*(d*.18+.065*Math.sin(time*2.456+d))
    touch(job,grip,d,key,y+.0009+.0191*(1-down),z+pull+.018*Math.cos(time*3.61+d),T,size,width)
  }
  return job
}
