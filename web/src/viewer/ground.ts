// The ground under the viewer: grids the engine made from the scene (see
// `Session.groundMap`), read here for walking, picking and the map.

export type V3 = [number, number, number]

const HEADER = 8

/** One set of grids: the ground's height, what stands on it, and the water. */
export class Grid {
  readonly n: number
  readonly minX: number
  readonly minZ: number
  readonly sizeX: number
  readonly sizeZ: number
  readonly height: Float32Array
  readonly cover: Float32Array
  readonly water: Float32Array

  constructor(data: Float32Array) {
    this.n = data[0]
    this.minX = data[1]
    this.minZ = data[2]
    this.sizeX = data[3]
    this.sizeZ = data[4]
    const cells = this.n * this.n
    this.height = data.subarray(HEADER, HEADER + cells)
    this.cover = data.subarray(HEADER + cells, HEADER + 2 * cells)
    this.water = data.subarray(HEADER + 2 * cells, HEADER + 3 * cells)
  }

  contains(x: number, z: number) {
    return x >= this.minX && z >= this.minZ && x <= this.minX + this.sizeX && z <= this.minZ + this.sizeZ
  }

  /** The cell a point is in. */
  index(x: number, z: number) {
    const n = this.n
    const i = Math.min(n - 1, Math.max(0, Math.floor(((x - this.minX) / this.sizeX) * n)))
    const j = Math.min(n - 1, Math.max(0, Math.floor(((z - this.minZ) / this.sizeZ) * n)))
    return j * n + i
  }

  /** The ground's height, smooth between cell centres. */
  heightAt(x: number, z: number) {
    const n = this.n
    const u = Math.min(n - 1, Math.max(0, ((x - this.minX) / this.sizeX) * n - 0.5))
    const v = Math.min(n - 1, Math.max(0, ((z - this.minZ) / this.sizeZ) * n - 0.5))
    const i = Math.min(n - 2, Math.floor(u))
    const j = Math.min(n - 2, Math.floor(v))
    const fu = u - i
    const fv = v - j
    const h = this.height
    const a = h[j * n + i]
    const b = h[j * n + i + 1]
    const c = h[(j + 1) * n + i]
    const d = h[(j + 1) * n + i + 1]
    return (a + (b - a) * fu) * (1 - fv) + (c + (d - c) * fu) * fv
  }

  /** The level of water that can be seen at a point, or null. */
  waterAt(x: number, z: number) {
    const index = this.index(x, z)
    const level = this.water[index]
    return level > this.height[index] + 0.01 ? level : null
  }
}

/** The whole scene coarsely, and the part people visit finely. */
export class Ground {
  constructor(
    readonly whole: Grid,
    readonly near: Grid | null,
  ) {}

  private grid(x: number, z: number) {
    return this.near?.contains(x, z) ? this.near : this.whole
  }

  height(x: number, z: number) {
    return this.grid(x, z).heightAt(x, z)
  }

  water(x: number, z: number) {
    return this.grid(x, z).waterAt(x, z)
  }

  /** What a camera or a foot rests on: the ground, or the water over it. */
  floor(x: number, z: number) {
    const grid = this.grid(x, z)
    return Math.max(grid.heightAt(x, z), grid.waterAt(x, z) ?? -Infinity)
  }

  /** Where a ray from `eye` along `direction` (a unit vector) first meets the floor. */
  pick(eye: V3, direction: V3, reach = 6000): { point: V3; water: boolean } | null {
    let before = 0
    let t = 0.2
    while (t < reach) {
      const x = eye[0] + direction[0] * t
      const y = eye[1] + direction[1] * t
      const z = eye[2] + direction[2] * t
      if (y < this.floor(x, z)) {
        let [a, b] = [before, t]
        for (let i = 0; i < 18; i++) {
          const m = 0.5 * (a + b)
          if (eye[1] + direction[1] * m < this.floor(eye[0] + direction[0] * m, eye[2] + direction[2] * m)) b = m
          else a = m
        }
        const point: V3 = [eye[0] + direction[0] * b, 0, eye[2] + direction[2] * b]
        point[1] = this.floor(point[0], point[2])
        return { point, water: this.water(point[0], point[2]) != null }
      }
      before = t
      t += Math.max(0.25, 0.015 * t)
    }
    return null
  }
}
