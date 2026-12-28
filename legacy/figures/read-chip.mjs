// Read animation tracks only from the user's local Mixamo FBX. No textures,
// browser session, player geometry or model files go into the motion bake.
import { readFileSync } from 'node:fs'
import * as THREE from 'three'
import { FBXLoader } from 'three/addons/loaders/FBXLoader.js'

const data = readFileSync(process.argv[2])
globalThis.window = { innerWidth: 1, innerHeight: 1, URL }
THREE.TextureLoader.prototype.load = () => new THREE.Texture()
const rig = new FBXLoader().parse(data.buffer.slice(data.byteOffset, data.byteOffset + data.length), '')
const clip = rig.animations.find((a) => a.duration && a.tracks.length > 0)
if (!clip) throw new Error('No animation in FBX')
const names = [
  'Hips',
  'Spine1',
  'Spine2',
  'Head',
  ...['Left', 'Right'].flatMap((s) =>
    [
      'Arm',
      'ForeArm',
      'Hand',
      'HandIndex1',
      'HandMiddle1',
      'HandPinky1',
      'UpLeg',
      'Leg',
      'Foot',
      'ToeBase',
    ].map((b) => s + b),
  ),
]
const bones = names.map((n) => rig.getObjectByName('mixamorig' + n))
if (bones.includes(undefined)) throw new Error('Expected a complete Mixamo body rig with hands and feet')
const inverse = bones.map((b) => b.getWorldQuaternion(new THREE.Quaternion()).invert())
const rate = 60
const mixer = new THREE.AnimationMixer(rig)
const action = mixer.clipAction(clip).setLoop(THREE.LoopOnce, 1)
action.clampWhenFinished = true
action.play()
const frames = []
const position = new THREE.Vector3(),
  rotation = new THREE.Quaternion()
for (let i = 0; i <= Math.round(clip.duration * rate); i++) {
  mixer.setTime(i / rate)
  rig.updateMatrixWorld(true)
  frames.push(
    bones.map((b, k) => [
      ...b.getWorldPosition(position).multiplyScalar(0.01).toArray(),
      ...b.getWorldQuaternion(rotation).multiply(inverse[k]).toArray(),
    ]),
  )
}
process.stdout.write(JSON.stringify({ rate, names, frames }))
