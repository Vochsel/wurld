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

| View | What | Legacy |
| --- | --- | --- |
| `hotel` | From across Enmore Road | the view `street`, same eye, aim and field of view |
| `corner` | From the far side of the crossing | the view `corner`; the picture `legacy/docs/warrenview.jpg`, which was taken at `hour` 20.3 |
| `road` | Up Enmore Road past the front | the view `road` |
| `mainbar` | Inside the front doors of the public bar | the room `mainbar` |
| `teddys` | From the street end of the bar upstairs | the room `teddys`; the picture `legacy/docs/teddys.jpg` |
| `aerial` | The block from above | the overview `hotel` |
| `footpath` | From the footpath down the hill | new |
| `garden` | The beer garden from over the back fence | new |

The legacy recipe has no routes; `enmore-road` and `corner-arc` are new.

The legacy views `mainbar` and `teddys` opened each room with its ceiling off. Here they are cameras inside the rooms, placed by eye to match the legacy pictures. The three street views take the legacy eye, aim and vertical field of view as they are.

At dusk (`hour` 19.7 to 21) the exposure opens by up to a stop and a half and the lamps are scaled down to match, as a camera would, so the sky still reads behind lit windows.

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

Compared with `legacy/worlds/warrenview`, feature by feature:

- People. The legacy rooms had patrons and bar staff, and the street had walkers.
- Moving traffic (the red car stands still at the corner), opening hours and the day's schedule.
- Looking down into a room with its ceiling off (the legacy `cuts`).
- The rooms behind the public bar: the lounge's machines and cashier, the kitchen's stoves and benches, the cellar's kegs and wine. Their walls and floors are here; what stood in them is not.
- Upstairs outside Teddy's bar room: the dining room's and corner room's furniture, the stair well's balustrade, the landing and the service rooms. The timber blinds, wall vents and the ladder on the back bar are missing too.
- In the public bar: the clock on its half barrel, the tills, coffee machine and fridges' contents, the gig board's drawing.
- Outside: the two air-conditioning units, the satellite dish, the stub pipes and painted-over vents, the roller-painted patch on the front wall, the ivy on the shed, the bunting, the wording on the signpost and on the garden fence, the light wound round the old tree's limbs.
- The speed-limit `50` painted on Enmore Road, the driveway apron and the patched asphalt of the legacy `kerbside`.
- The legacy tree species: the garden's weeping fig is the library's fig, the strelitzias and philodendrons are library shrubs.
- Sound.

## Pictures

Legacy drew every poster, picture and mural with canvas code; it shipped no image files, and none is copied. Here each is a procedural stand-in made by the venue `picture` operation from flat shapes: the cockatoo and flower murals on the garden wall, the cockatoo over Teddy's mantel, the shoes, the glass, the sunburst posters. The mural with words has bars in place of its lettering. The rugs are made by the `rug` operation.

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
