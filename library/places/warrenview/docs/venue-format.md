# The venue file

A venue file describes one measured building as data. The nodes `venue`, `venue_points`, `venue_lights` and `venue_terrain` read it. `hotel.json` is the first one.

## Frame

Positions are `[s, q]` in metres: `s` along the building's front wall, `q` in from it. Heights are above the venue's own zero, the floor at the street corner. `frame.at` is where `[0, 0]` stands on the map (x east, y north), `frame.turn` is the front wall's bearing in degrees anticlockwise from east, and `frame.lift` is the world height of the venue's zero.

The whole venue is built in this frame and placed as one instance, so tile and brick patterns line up with its walls.

## Top level

| Key | Meaning |
| --- | --- |
| `venue` | Format version, 1 |
| `frame` | `at`, `turn`, `lift` |
| `outline` | The outer walls as `[s, q]` corners. Wall `i` runs from corner `i` to the next |
| `floor`, `top`, `base` | Height of the upper floor, of the wall top, and of the footing below zero |
| `skin`, `lining` | Thickness of the outer wall, and how far in the inner lining stands |
| `finishes` | Named finishes used by default: `wall`, `inner`, `frame`, `glass`, `door`, `iron`, `step` |
| `openings` | For each wall index, a list of openings |
| `fall` | The measured street: `profile` is `[s, height]` pairs along the front; `front` and `back` are the slopes away from it |
| `parts` | Named lists of operations: the `shell`, and one part for each room, each with its floor height `y` |

## Finishes

A finish is `"#rrggbb"` or `"#rrggbb|kind"`. Kinds: paint, render, wood, boards, steel, brass, walltile, glaze, brick, oldbrick, concrete, rooftile, iron, lino, carpet, leather, velvet, cloth, tile, encaustic, marble, herring, persian, glass, mirror, glow, asphalt, weatherboard, lace, chalk. `glass` transmits light. `glow` emits it, scaled by the node's `glow` parameter. A colour with no kind is `paint`, the even finish of an inside wall; `render` is painted render out of doors, streaked darker down the wall by rain, with a slight relief.

## Openings

`{ "a", "b", "sill", "head" }` are metres along the wall and heights. `spring` makes an arch that springs at that height. `kind` says what fills the hole:

| Kind | What it makes |
| --- | --- |
| `sash` (default) | A sash window. `cols`, `rows` set the panes |
| `barred` | A window behind iron bars |
| `fixed`, `wide` | Plate glass with mullions |
| `door` | Timber doors: `leaves`, `glazed`, `col`, `case` |
| `way` | An open doorway |
| `porch` | A recessed entry: `deep`, `floor` |
| `hole` | Nothing |

The shell and the room linings cut the same openings, which is what makes the rooms visible from the street.

## Operations

Each is `{ "op": name, ... }`. Most take a wall as `"wall": index` (add `"inside": true` for its inner face) or as `"run": [[s, q], [s, q]]`, and a `finish`.

| Op | What it makes |
| --- | --- |
| `shell` | The outer walls with all their openings fitted |
| `bands`, `band` | Courses along walls: dados, string courses, cornices |
| `eaves` | Soffit and gutter round the outline |
| `hips` | Hipped roofs over rectangles, with ridge capping |
| `chimney` | A stack with a hood |
| `awning` | A street awning with fascia lettering, rods and downlights |
| `letters` | Lettering on a wall |
| `picture` | An original framed picture or mural panel from a few colours and a seed. `motif` says what it shows, in flat painted shapes: `blocks` (the default), `blooms`, `bird` (a cockatoo among flowers), `shoes`, `rays` (a sunburst), `glass`, `words` (bars standing in for lettering, over flowers). The first colour is the ground |
| `rug` | A patterned rug on the floor of `rect`: a border with a pale stripe and a row of diamonds, a field of small diamonds, a scalloped medallion and a quarter of one in each corner. `colors` are field, border, accent, pale |
| `wall`, `lining` | Inner walls with holes, and the linings of outer walls |
| `piece`, `box`, `boxes`, `pole`, `cyl`, `level`, `mass`, `ribbon` | Plain solids: joinery, counters, floors, ceilings, rugs |
| `beams` | Rafters or joists across a rectangle |
| `curtain` | A pleated curtain along a run |
| `stairs` | A flight of steps |
| `put`, `ring`, `row` | Where furniture stands: single places `[s, q, y, turn]`, seats round a table, things along a line. `what` names the kind, which `venue_points` reads back. `"ground": true` stands a `put` on the measured street. The kinds `hotel.json` uses: stool, table, booth, armchair, glass, taps, candle, pendant, bottle, pole; in the garden umbrella, cafe, picnic, planter, palm, tree; in the street tree, gum, shrub, bin, bench, sign |
| `light` | Lamps: `at`, `intensity`, `color`, `radius`, `cone`, and `group` (`room` or `street`) |

A mistake in the file is reported with its part, the number of the operation and what was expected.

A `box` lays each of its faces in that face's own plane, so bricks and tiles keep their shape round a pier.
