// Rows 0–101 are the captured skeleton. 102–105 carry appearance and water.
// Two extra frames along each forearm spread pronation from elbow to wrist.
// They use the same four-weight vertex format and the same draw call.
import { Matrix4, Quaternion, Vector3, MathUtils } from 'three'

const arms = [{ forearm: 16, first: 36 }, { forearm: 26, first: 38 }]
export const PALETTE_WIDTH = 126

const position = new Vector3(), unit = new Vector3(1,1,1), xAxis = new Vector3(1,0,0)
const rotation = new Quaternion(), relative = new Quaternion(), roll = new Quaternion()
const world = new Matrix4()

export function prepareSkin(m) {
  if (m.hand) {
    // Only the hands carry an optional closed grip. Keep the on-disk
    // stream sparse and expand once when the skin is first uploaded.
    for (const [key,field] of [['grasp','held'],['tangent','heldNormal']]) {
      const source=m[key], values=new source.constructor(4*m.kind.length)
      m.hand.forEach((v,i)=>values.set(source.subarray(i*4,i*4+4),v*4))
      m.lists[field]=[values,4,true]
    }
  }
  const bind = m.rest.map(b => new Matrix4().set(...b.inv, 0,0,0,1))
  const bone = m.bone.slice(), weight = m.weight.slice()
  const pronation = []
  for (const { forearm, first } of arms) {
    const inv = m.rest[forearm].inv, length = m.rest[forearm + 1].t[0]
    pronation.push(new Quaternion().fromArray(m.rest[forearm + 1].q).invert())
    for (let i = 0; i < m.bone.length; i++) {
      if (m.bone[i] !== forearm || !weight[i]) continue
      // Project the bind vertex onto the forearm's longitudinal axis.
      const v = (i >> 2) * 3
      let x = inv[3]
      for (let j = 0; j < 3; j++) x += inv[j] * (m.lo[j] + (m.hi[j] - m.lo[j]) * m.pos[v + j] / 65535)
      const t = 2 * MathUtils.smoothstep(x / length, .065, .96)
      const start = t < 1 ? forearm : first
      const end = t < 1 ? first : first + 1
      const amount = Math.round(weight[i] * (t < 1 ? t : t - 1))
      const limit = (i & ~3) + 4
      let spare = i & ~3
      while (spare < limit && weight[spare]) spare++
      if (spare === limit || amount === weight[i]) {
        bone[i] = amount * 2 >= weight[i] ? end : start
      } else {
        bone[i] = start
        weight[i] -= amount
        bone[spare] = end
        weight[spare] = amount
      }
    }
  }
  m.lists.bone[0] = bone
  m.lists.weight[0] = weight
  return { bind, pronation }
}

function write(data, at, transform, inverse) {
  const e = world.compose(position, rotation, unit).premultiply(transform).multiply(inverse).elements
  for (let j = 0; j < 3; j++) {
    data[at++] = e[j]
    data[at++] = e[j+4]
    data[at++] = e[j+8]
    data[at++] = e[j+12]
  }
}

export function skin(data, at, model, X, W, { bind, pronation }, list) {
  const count = list ? list.length : bind.length
  for (let i = 0; i < count; i++) {
    const b = list ? list[i] : i
    position.fromArray(X, b * 3)
    rotation.fromArray(W, b * 4)
    write(data, at + b * 12, model, bind[b])
  }
  for (let i = 0; i < arms.length; i++) {
    const { forearm: b, first } = arms[i]
    const wrist = b + 1
    if (list) {
      for (let j = wrist+1; j <= wrist+6; j++) data.copyWithin(at + j*12, at + wrist*12, at + wrist*12+12)
      for (let j = first; j <= first+1; j++) data.copyWithin(at + j*12, at + b*12, at + b*12+12)
      continue
    }
    position.fromArray(X, b * 3)
    rotation.fromArray(W, b * 4)
    // Project only the twist onto X. Flexion remains at the wrist and
    // finger / prop attachments continue to use the unmodified hand.
    relative.copy(rotation).invert().multiply(roll.fromArray(W, wrist * 4)).multiply(pronation[i])
    const twist = 2 * Math.atan2(relative.x * Math.sign(relative.w), Math.abs(relative.w))
    const amount = MathUtils.clamp(twist, -1.86, 1.86) * (1 - MathUtils.smoothstep(Math.abs(twist), 2.4, Math.PI))
    roll.setFromAxisAngle(xAxis, amount * .5)
    for (let j = first; j <= first+1; j++) {
      rotation.multiply(roll)
      write(data, at + j * 12, model, bind[b])
    }
  }
}


// Rows 120–125 carry the left and right handle frames.
export function skinHandles(data,at,model,handles){
  let mask=0
  if(handles)for(const [i,handle] of handles.entries()) {
    if(!handle)continue
    mask|=1<<i
    const e=world.multiplyMatrices(model,handle).elements
    let start=at+4*(120+i*3)
    for(let j=0;j<3;j++)for(let k=0;k<4;k++)data[start++]=e[j+k*4]
  }
  data[at+105*4+3]=mask
}
