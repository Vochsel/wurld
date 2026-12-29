// Types for WURLD scripts: `import { place, grid, ... } from "wurld"`.
// Units are metres, seconds and degrees. Y is up, X east, Z south. Colour is linear RGB.

/** An expression the engine evaluates when it cooks. Make one with expr`...` or `"=..."`. */
export class Expr {
  constructor(source: string)
  readonly source: string
}
/** A number, or an expression that gives one: `2`, `p.size`, expr`$F * 2`, `"=$F * 2"`. */
export type Num = number | Expr | `=${string}`
export type Bool = boolean | Expr | `=${string}`
export type Str = string | Expr
/** Three numbers: a position or size in metres, or a linear colour. */
export type Vec3 = [Num, Num, Num] | Expr | `=${string}`
/** A node wired to an input. */
export type Wire = Node
/** Nodes wired to an input that takes several. Lists may nest; null and false are skipped. */
export type Wires = Node | null | undefined | false | Wires[]
export type ValueType = 'any' | 'geometry' | 'field' | 'height_field' | 'volume' | 'scene' | 'material' | 'skeleton' | 'clip' | 'number' | 'vec3' | 'string'

/** A node in the graph. Every node type that has an input is also a method: `a.transform({...})` wires `a` to the first input. */
export interface Node {
  /** Names the node. Unnamed nodes take the name they are exported under, or their type. */
  as(name: string): this
  /** A note for people reading the graph. */
  note(text: string): this
  /** Where the node sits in the graph inspector. */
  ui(x: number, y: number): this
  /** Sets more parameters or inputs. */
  set(values: Record<string, unknown>): this
}
export const Node: { prototype: Node }

/** An expression as a template: expr`max(2, 62 - abs(${p.hour} - 12) * 9)`. Values dropped in are written as the expression language reads them. */
export function expr(strings: TemplateStringsArray | string, ...values: unknown[]): Expr
/** Reads a parameter by path: `ch("../hour")` of the graph, `ch("../node/name")` of a sibling node. */
export function ch(path: string): Expr
/** The frame being cooked. */
export const $F: Expr
/** Seconds: `$F / $FPS`. */
export const $T: Expr
export const $FPS: Expr
/** The world seed. */
export const $SEED: Expr
/** Inside a `foreach`: the iteration, from 0. */
export const $ITER: Expr
/** Inside a `foreach`: the number of iterations. */
export const $NITER: Expr

export interface ParamSpec {
  /** Inferred from the default when left out: a number is `float`, `choices` make an `enum`. */
  type?: 'float' | 'int' | 'bool' | 'vec3' | 'color' | 'string' | 'enum' | 'code'
  default?: number | boolean | string | [number, number, number]
  /** Slider range. Not enforced. */
  min?: number
  max?: number
  choices?: string[]
  doc?: string
}
/** Declares a graph's own parameters; returns a reference to each, usable as any value and inside `expr`. */
export function params<T extends Record<string, ParamSpec | number | boolean | string | [number, number, number]>>(spec: T): { [K in keyof T]: Expr }

export interface Camera {
  name?: string
  position: [number, number, number]
  target: [number, number, number]
  fov?: number
  fstop?: number
  focus?: number
}
export interface GraphSpec {
  /** `category/name` for an asset, the folder name for a place. */
  id?: string
  name?: string
  category?: string
  tags?: string[]
  /** An SPDX identifier, such as `CC0-1.0`. Library files must state it. */
  licence?: string
  author?: string
  /** Where the design came from. Library files must state it. */
  source?: string
  description?: string
  /** The camera for thumbnails. */
  preview?: Camera | { camera: Camera }
  /** Approximate size with default parameters. */
  bounds?: { min: [number, number, number]; max: [number, number, number] }
  /** From `params({...})`, or the same object written here. */
  params?: Record<string, unknown>
  /** Inputs of an asset, read inside by `input({ name })`: a type, or `{ type, doc }`. */
  inputs?: Record<string, ValueType | { type: ValueType; doc?: string }>
  /** The node whose value is the graph's result. */
  output?: Node
  /** The node an editor shows, if not the output. */
  display?: Node
  /** Nodes to keep and name though the output does not read them. */
  nodes?: Record<string, Node>
}
export interface PlaceSpec extends GraphSpec {
  /** A scene node, or a list of geometry to make a scene of (see `environment`). */
  scene?: Node | Wires[]
  /** With a list in `scene`: the sun, sky and main camera. */
  environment?: SceneOutputParams
  /** Named views added to the scene. */
  cameras?: Record<string, Omit<SceneCameraParams, 'name' | 'scene'>>
  /** Named camera flights added to the scene. */
  routes?: Record<string, Omit<SceneRouteParams, 'name' | 'scene'>>
  /** Story files shot in this place, beside the place file. */
  stories?: string[]
  survey?: string
}
/** A finished graph: what a script exports as its default. */
export class Graph {
  toJSON(exported?: Record<string, unknown>): object
}
/** A place: a graph whose output is a scene. */
export function place(spec: PlaceSpec): Graph
/** A node that instances a library asset: `asset("rock/boulder", { seed: 3 })`. Name its inputs in the same object. */
export function asset(id: string, params?: Record<string, unknown>): Node
/** Defines an asset: a graph others use as a node. */
export function asset(spec: GraphSpec): Graph
/** A plain graph. */
export function graph(spec: GraphSpec): Graph
/** A node of any type by its catalogue name. */
export function node(type: string, ...args: unknown[]): Node

/** A random number in 0..1 for a seed and an index: the same everywhere, in any order. */
export function rand(seed?: number, index?: number): number
export interface Random {
  (): number
  range(low: number, high: number): number
  /** A whole number from 0 to count - 1. */
  int(count: number): number
  pick<T>(list: T[]): T
}
/** A seeded random sequence. `Math.random` is not available in scripts. */
export function random(seed?: number): Random
export function lerp(a: number, b: number, t: number): number
export function clamp(x: number, low?: number, high?: number): number
export function smoothstep(a: number, b: number, x: number): number
/** Maps `x` from the range a..b to c..d. */
export function fit(x: number, a: number, b: number, c: number, d: number): number
export function radians(degrees: number): number
export function degrees(radians: number): number
/** Rounds to `places` decimals (3 if not given). */
export function round(x: number, places?: number): number
/** A linear colour from sRGB hex: `color("#c8a064")`. */
export function color(hex: string): [number, number, number]
/** A mistake in a script, with the script line it happened on. */
export class ScriptError extends Error {
  where: { file: string; line: number; column: number } | null
}
