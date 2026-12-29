// A module: imported by maths.js, to prove imports resolve the same everywhere.
import { $ITER, box, expr } from "wurld"

export function spiral(count) {
  const step = box({ size: [1, 0.1, 0.3], centre: [expr`cos(${$ITER} * 0.5) * ${Math.log(count)}`, expr`${$ITER} * 0.1`, 0] })
  return step.foreach({ count })
}
