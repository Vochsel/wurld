// Parity: numbers a script computes must be the same bits in every engine.
// Every replaced Math function, with awkward arguments, feeds a parameter.
import { box, color, graph, merge, rand, random, round, fit, smoothstep } from "wurld"
import { spiral } from "./parts/spiral.js"

const r = random(42)
const xs = [0.1, 1 / 3, 2.5, 1e-9, 123456.789, Math.PI / 7]
const one = ["sin", "cos", "tan", "atan", "sinh", "tanh", "asinh", "exp", "expm1", "log", "log2", "log10", "log1p", "cbrt"]
const boxes = []
for (const name of one) {
  for (const x of xs) {
    // Kept finite: a parameter cannot hold Infinity.
    const a = Math[name](Math.min(x, 30))
    const b = Math.asin(Math.sin(x)) + Math.acos(Math.cos(x)) + Math.cosh(Math.min(x, 9))
    const c = Math.pow(x, 0.37) + Math.atan2(x, 3) + Math.hypot(x, 2) + Math.acosh(1 + x) + Math.atanh(Math.min(x, 0.9))
    boxes.push(box({ size: [a, b, c], centre: [r(), r.range(-5, 5), rand(7, boxes.length)] }))
  }
}
const tinted = boxes.slice(0, 4).map((b, i) => b.surface({ name: `parity/${i}`, base_color: color(["#c8a064", "#102030", "#ffffff", "#7f7f7f"][i]) }))
const extra = box({ size: [round(Math.sqrt(2), 5), fit(0.3, 0, 1, 10, 20), smoothstep(0, 1, 0.3)], divisions: r.int(9) + 1 })

export default graph({ output: merge(boxes, tinted, extra, spiral(24)) })
