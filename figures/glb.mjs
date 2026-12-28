// Reads one of the downloaded .glb files into plain arrays.
import fs from 'fs'
import { MeshoptDecoder } from 'three/examples/jsm/libs/meshopt_decoder.module.js'
import * as THREE from 'three'
const KIND = { 5120: Int8Array, 5121: Uint8Array, 5122: Int16Array, 5123: Uint16Array, 5125: Uint32Array, 5126: Float32Array }, SIZE = { SCALAR: 1, VEC2: 2, VEC3: 3, VEC4: 4, MAT4: 16 }, FULL = { 5120: 127, 5121: 255, 5122: 32767, 5123: 65535 }
export async function open(file) {
  await MeshoptDecoder.ready; const b = fs.readFileSync(file), n = b.readUInt32LE(12), j = JSON.parse(b.subarray(20, 20 + n)), bin = b.subarray(28 + n), views = new Map()
  const view = (i) => { if (views.has(i)) return views.get(i); const v = j.bufferViews[i], x = v.extensions?.EXT_meshopt_compression; let o; if (x) { o = new Uint8Array(x.count * x.byteStride); MeshoptDecoder.decodeGltfBuffer(o, x.count, x.byteStride, new Uint8Array(bin.buffer, bin.byteOffset + (x.byteOffset || 0), x.byteLength), x.mode, x.filter) } else o = new Uint8Array(bin.subarray(v.byteOffset || 0, (v.byteOffset || 0) + v.byteLength)); const r = { o, stride: x?.byteStride || v.byteStride }; views.set(i, r); return r }
  const read = (i) => { const a = j.accessors[i], T = KIND[a.componentType], c = SIZE[a.type], out = new Float64Array(a.count * c); const fill = (view_, off, count, at) => { const { o, stride } = view(view_), s = stride || c * T.BYTES_PER_ELEMENT, d = new DataView(o.buffer, o.byteOffset), get = { 5120: 'getInt8', 5121: 'getUint8', 5122: 'getInt16', 5123: 'getUint16', 5125: 'getUint32', 5126: 'getFloat32' }; return (k, e, t = a.componentType) => d[get[t]](off + k * (stride || c * KIND[t].BYTES_PER_ELEMENT) + e * KIND[t].BYTES_PER_ELEMENT, true) }
    const k_ = a.normalized ? 1 / FULL[a.componentType] : 1; if (a.bufferView != null) { const g = fill(a.bufferView, a.byteOffset || 0); for (let k = 0; k < a.count; k++) for (let e = 0; e < c; e++) out[k * c + e] = g(k, e) * k_ }
    if (a.sparse) { const s = a.sparse, I = view(s.indices.bufferView), V = view(s.values.bufferView), di = new DataView(I.o.buffer, I.o.byteOffset), dv = new DataView(V.o.buffer, V.o.byteOffset), IT = KIND[s.indices.componentType], gi = { 5121: 'getUint8', 5123: 'getUint16', 5125: 'getUint32' }[s.indices.componentType], gv = { 5120: 'getInt8', 5122: 'getInt16', 5126: 'getFloat32', 5121: 'getUint8', 5123: 'getUint16' }[a.componentType], is = I.stride || IT.BYTES_PER_ELEMENT, vs = V.stride || c * T.BYTES_PER_ELEMENT; for (let k = 0; k < s.count; k++) { const at = di[gi]((s.indices.byteOffset || 0) + k * is, true); for (let e = 0; e < c; e++) out[at * c + e] = dv[gv]((s.values.byteOffset || 0) + k * vs + e * T.BYTES_PER_ELEMENT, true) * k_ } }
    return out }
  const parent = j.nodes.map(() => -1); j.nodes.forEach((x, i) => x.children?.forEach((c) => (parent[c] = i)))
  const local = (x) => (x.matrix ? new THREE.Matrix4().fromArray(x.matrix) : new THREE.Matrix4().compose(new THREE.Vector3(...(x.translation || [0, 0, 0])), new THREE.Quaternion(...(x.rotation || [0, 0, 0, 1])), new THREE.Vector3(...(x.scale || [1, 1, 1]))))
  const world = []; const W = (i) => (world[i] ||= parent[i] < 0 ? local(j.nodes[i]) : W(parent[i]).clone().multiply(local(j.nodes[i]))); j.nodes.forEach((_, i) => W(i))
  const image = (i) => { const v = j.bufferViews[j.images[i].bufferView]; return bin.subarray(v.byteOffset || 0, (v.byteOffset || 0) + v.byteLength) }
  return { j, read, parent, world, image, THREE }
}
