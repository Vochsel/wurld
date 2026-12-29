# The Warren View Hotel

A corner pub at 2 Stanmore Road, Enmore, Sydney ([OpenStreetMap node 2958845941](https://www.openstreetmap.org/node/2958845941)), and 200 m of the streets round it. Ported from `legacy/worlds/warrenview` (pull request 1 of the Three.js WURLD) to the Rust node graph on 29 December 2026.

This is an independent reconstruction. The hotel had no part in it.

## Files

| File | What it is |
| --- | --- |
| `place.json` | The graph: ground, streets, neighbours, the hotel, furniture, lamps, views and routes |
| `hotel.json` | The hotel as data: its outline, openings, finishes and rooms. The format is in [venue-format.md](venue-format.md) |
| `survey/geo.json` | The street map extract, under the ODbL. See [CREDITS.md](../CREDITS.md) |

## Parameters

- `hour`: local time on 19 December (UTC+11). Sets the sun. Street lamps, lit windows, awning lights and the red car's lamps come on between 19.5 and 20.2 and go off between 5.4 and 6.2.
- `weather`: the sky preset. `night` and `golden_hour` choose their own light whatever the hour, so set `lamps` to 1 with `night`.
- `lamps`: -1 follows the hour; 0 to 1 sets the lamps by hand.
- `radius`: how far out buildings and trees are built.
- `tree_lod`: detail of the trees.

## Views and routes

`hotel` (the legacy opening view from across Enmore Road), `corner` (the legacy picture `legacy/docs/warrenview.jpg`), `road`, `mainbar` and `teddys` (the legacy picture `legacy/docs/teddys.jpg`). The legacy recipe has no routes; `enmore-road` and `corner-arc` are new.

The legacy views `mainbar` and `teddys` opened each room with its ceiling off. Here they are cameras inside the rooms, placed by eye to match the legacy pictures.

## What is measured

Carried over from the legacy reference, `legacy/.agents/skills/wurld-worlds/references/warrenview.md`. Nothing was re-measured for this port.

| Part | How it was found | How far to trust it |
| --- | --- | --- |
| Outline | OpenStreetMap's, squared up along Enmore Road | The frame for everything else: metres along the front wall (`s`) and in from it (`q`), turned 65.18° from east |
| Enmore Road front | One private photograph from December 2026. Its camera was worked out from the outline | Heights to about 15 cm |
| Stanmore Road front | A photograph from 2017 | Doors and windows are in the right order. Anything changed since then is missing |
| Roof, rear lounge and garden plan | A New South Wales Government aerial | The shape. Heights at the back are estimates |
| Teddy's, upstairs | Three published photographs. The windows fixed each camera | The three agree on the bar to about 10 cm |
| Public bar | Photographs from 2017 and 2025 | Laid out by eye |
| Street | Falls about two metres past the building, from the same December photograph | Smoothed beyond the block |
| Three power poles | Placed by the legacy recipe from the photographs | Positions only. Which way the side-street lantern reaches is a guess |

## What is guessed

- Stairs, kitchens, toilets, the rooms at the back and the contents of the garden.
- The neighbours. Their outlines and most heights are mapped; their styles, roofs, fronts, colours, shop names, fences and gardens come from rules in the `lot_buildings` node. No neighbour looks like the real building on its lot.
- Road widths. The survey's are estimates by rule, scaled by 0.92 here because the legacy recipe narrowed Enmore Road from 11 m to 10 m by eye. Footpaths are 2.8 m everywhere.
- Lane markings, by Australian rules, not by survey.
- Power poles other than the three above: one side of each road, every 42 m. Wires run pole to pole with a service drop to each nearby building.
- Parked cars, their kinds and colours. The red car in the `corner` view stands where the car in the legacy picture is.
- Trees. The survey says where a tree is and how tall, not what it is. Species are drawn at random from five library trees; the legacy recipe's mix of plane, paperbark, gum and fig is not reproduced.
- Back yards and lanes: grass, dirt and concrete by noise.
- Furniture models. The stools, tables, booth, armchairs, lamps, bottles and glasses are library assets standing where the legacy rooms put theirs. They are not copies of the hotel's furniture.
- All light strengths and colours.

## Not ported

- People. The legacy rooms had patrons and bar staff, and the street had walkers.
- Moving traffic, opening hours and the day's schedule.
- The garden's planting and its mural, beyond the panels on the garden wall.
- The speed-limit `50` painted on Enmore Road.
- The legacy tree species and the legacy `kerbside` rules for what stands along the kerb.
- Sound.

## Sources

Checked by the legacy authors on 28 December 2026 and not checked again for this port. None of the photographs or the aerial is in this repository.

- One privately supplied photograph of the Enmore Road front.
- [The hotel](https://www.warrenviewhotel.com.au/) and [Teddy's](https://www.teddysenmore.com.au/), and [Warrane's page for Teddy's](https://warrane.co/teddys-warren-view-hotel/).
- [Time Gents, 5 February 2017](https://timegents.com/2017/02/05/the-warren-view-hotel-enmore/), for the Stanmore Road front and the older bar.
- Concrete Playground on [the opening](https://concreteplayground.com/sydney/food-drink/teddys-enmore-the-warren-view-hotel) and [the bar](https://concreteplayground.com/sydney/bars/teddys-enmore-2), [PubTIC](https://pubtic.com.au/warren-view-discreetly-unveils-teddys/), [Hospitality Magazine](https://www.hospitalitymagazine.com.au/sydneys-inner-west-welcomes-neighbourhood-bar-teddys/), and Time Out on [the hotel](https://www.timeout.com/sydney/bars/the-warren-view-hotel) and [Teddy's](https://www.timeout.com/sydney/bars/teddys).
- NSW Imagery on SIX Maps, © State of New South Wales (Spatial Services, a business unit of the Department of Customer Service NSW). For current information go to spatial.nsw.gov.au. Spatial Services licenses its [website material](https://www.spatial.nsw.gov.au/copyright) under CC BY 4.0. Some of its own pages give other Creative Commons terms for this imagery, so check them before copying any of it. Only measurements were taken here.
- The street map, `survey/geo.json`, under the [ODbL](https://opendatacommons.org/licenses/odbl/1-0/).

## Change it

- `hotel.json` holds every measurement. Openings are `{ "a", "b", "sill", "head" }` along each wall of the outline, and both the shell and the rooms cut the same holes, so a window outside is the same window inside.
- `place.json` holds the views, the light, the streets and what stands in them.
- The nodes are in `crates/wurld-nodes/src/build`: `venue.rs` (the hotel), `city.rs` (map, streets, poles, wires), `lots.rs` (neighbours), `fittings.rs` (furniture and cars), `joinery.rs` (walls, windows, doors, lettering, finishes).
