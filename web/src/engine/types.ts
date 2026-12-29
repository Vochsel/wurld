// The shapes that cross between the studio and the engine. They mirror the
// JSON the Rust side writes (crates/wurld-web/src/engine.rs).

export type ParamValue = number | boolean | string | ParamValue[]

export interface ParamDef {
  name: string
  type: 'float' | 'int' | 'bool' | 'vec3' | 'color' | 'string' | 'enum' | 'code'
  default: ParamValue
  min?: number
  max?: number
  choices?: string[]
  doc?: string
}

export interface InputDef {
  name: string
  type: string
  kind?: 'required' | 'optional' | 'multi'
  doc?: string
}

/** A node type: a built-in from the catalog, or a library asset. */
export interface NodeType {
  name: string
  category: string
  doc: string
  inputs: InputDef[]
  output: string
  params: ParamDef[]
  time_dependent?: boolean
  feedback?: boolean
}

export interface GraphNode {
  type: string
  inputs?: Record<string, string | string[]>
  params?: Record<string, ParamValue>
  note?: string
  ui?: [number, number]
}

export interface Meta {
  id?: string
  name?: string
  category?: string
  tags?: string[]
  licence?: string
  author?: string
  source?: string
  description?: string
  [key: string]: unknown
}

/** A graph file. Unknown keys are kept as they are. */
export interface GraphDoc {
  wurld: number
  kind?: 'graph' | 'asset' | 'place'
  meta?: Meta
  params?: ParamDef[]
  inputs?: InputDef[]
  nodes: Record<string, GraphNode>
  output: string
  display?: string
  place?: { survey?: string; stories?: string[] }
}

export interface Camera {
  name?: string
  position: [number, number, number]
  target: [number, number, number]
  up?: [number, number, number]
  fov: number
  fstop?: number
  focus?: number
  near?: number
  far?: number
}

export interface CookError {
  kind: string
  node?: string | null
  /** The node of the open graph the error is in or under. */
  top?: string | null
  param?: string | null
  input?: string | null
  message: string
  text: string
}

export interface NodeStat {
  path: string
  type: string
  seconds: number
  summary: string
}

export interface CookStats {
  nodes: NodeStat[]
  planned: number
  cached: number
  plan_seconds: number
  cook_seconds: number
}

export interface SceneInfo {
  bounds: { min: [number, number, number]; max: [number, number, number] } | null
  framing: Camera
  cameras: Camera[]
  routes: { name: string; duration: number; looped: boolean }[]
  sun: unknown
  meshes: number
  instances: number
  polygons: number
  materials: number
  lights: number
  water: number
  volumes: number
}

export type CookResult =
  | { ok: true; output: string; type: string; stats: CookStats; scene: SceneInfo | null; ms: number }
  | { ok: false; error: CookError; ms: number }

export interface StoryShot {
  beat: string
  beat_title: string
  id: string
  place: string
  start: number
  duration: number
  captions: { at: number; duration: number; text: string }[]
  transition: unknown
}

export interface StoryInfo {
  ok: true
  id: string
  title: string
  fps: number
  resolution: [number, number]
  duration: number
  shots: StoryShot[]
}

export type StoryFrame =
  | {
      ok: true
      shot: { id: string; beat: string; place: string; start: number; local: number }
      frame: number
      camera: Camera
      captions: string[]
      fade: number
      output: string
      stats: CookStats
      scene: SceneInfo
      ms: number
    }
  | { ok: false; error: CookError; ms: number }

export interface ViewStats {
  meshes: number
  meshes_uploaded: number
  materials: number
  instances: number
  /** Placements in the scene; more than `instances` when it was thinned. */
  placed: number
  visible_instances: number
  draw_calls: number
  triangles: number
  frames: number
  msaa: number
  /** Milliseconds the last frame took to submit. */
  ms: number
}

export interface EngineInfo {
  version: string
  backend: string
  adapter: string
  catalog: NodeType[]
  /** Whether the engine runs in a worker, off the interface thread. */
  threaded: boolean
  /** Whether the engine can path trace a still: the "Render" button shows only then. */
  pathTrace?: boolean
  /** Whether the renderer draws ripples where water is touched. */
  ripple?: boolean
  /** Whether the renderer has its own resolution scale. */
  renderScale?: boolean
}

/** A route sampled every `step` seconds: seven numbers a pose (position, target, field of view). */
export interface RouteSamples {
  name: string
  duration: number
  looped: boolean
  step: number
  poses: number[]
}

export interface SubjectBounds {
  name: string
  min: [number, number, number]
  max: [number, number, number]
}

export interface LibraryEntry {
  id: string
  name: string
  path: string
  category: string
  tags: string[]
  description: string
  licence: string
  author: string
  source: string
  params: ParamDef[]
  inputs: InputDef[]
  nodes: number
  /** The script this graph is compiled from, if it is written as code. */
  script?: string
  stories?: string[]
  bounds?: unknown
}

export interface LibraryStory {
  id: string
  title: string
  path: string
  fps: number
  shots: number
  duration: number
  places: string[]
}

export interface LibraryIndex {
  assets: LibraryEntry[]
  places: LibraryEntry[]
  stories: LibraryStory[]
  /** Graphs written as code (`.js`), by library path. */
  scripts?: string[]
  data: { path: string; bytes: number }[]
}
