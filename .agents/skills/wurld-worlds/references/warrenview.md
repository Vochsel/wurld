# The Warren View Hotel

A corner pub at 2 Stanmore Road, Enmore, Sydney, [OpenStreetMap node 2958845941](https://www.openstreetmap.org/node/2958845941). Built 28 December 2026. This is an independent reconstruction. The hotel had no part in it.

## What is measured

| Part | How it was found | How far to trust it |
| --- | --- | --- |
| Outline | OpenStreetMap’s, squared up along Enmore Road | The frame for everything else. Metres along the front wall and in from it, turned 65.18° from east |
| Enmore Road front | One private photograph from December 2026. Its camera was worked out from the outline | Heights to about 15 cm |
| Stanmore Road front | A photograph from 2017 | Doors and windows are in the right order. Anything changed since then is missing |
| Roof, rear lounge and garden plan | A New South Wales Government aerial | The shape. Heights at the back are estimates |
| Teddy’s, upstairs | Three published photographs. The windows fixed each camera | The three agree on the bar to about 10 cm |
| Public bar | Photographs from 2017 and 2025 | Laid out by eye |
| Street | Falls about two metres past the building, from the same December photograph | Smoothed beyond the block |

Stairs, kitchens, toilets, the rooms at the back and the contents of the garden are guesses. The neighbours have mapped outlines. Their heights, roofs, fronts and gardens follow rules. The people, cars and opening hours are simulated.

Every picture on the walls is original, including the garden mural, which only follows the spirit of the real one. The model has no beer brands, posters, number plates or people from the photographs.

## Sources

Checked 28 December 2026. None of the photographs or the aerial is in this repository.

- One privately supplied photograph of the Enmore Road front.
- [The hotel](https://www.warrenviewhotel.com.au/) and [Teddy’s](https://www.teddysenmore.com.au/), and [Warrane’s page for Teddy’s](https://warrane.co/teddys-warren-view-hotel/).
- [Time Gents, 5 February 2017](https://timegents.com/2017/02/05/the-warren-view-hotel-enmore/), for the Stanmore Road front and the older bar.
- Concrete Playground on [the opening](https://concreteplayground.com/sydney/food-drink/teddys-enmore-the-warren-view-hotel) and [the bar](https://concreteplayground.com/sydney/bars/teddys-enmore-2), [PubTIC](https://pubtic.com.au/warren-view-discreetly-unveils-teddys/), [Hospitality Magazine](https://www.hospitalitymagazine.com.au/sydneys-inner-west-welcomes-neighbourhood-bar-teddys/), and Time Out on [the hotel](https://www.timeout.com/sydney/bars/the-warren-view-hotel) and [Teddy’s](https://www.timeout.com/sydney/bars/teddys).
- NSW Imagery on SIX Maps, © State of New South Wales (Spatial Services, a business unit of the Department of Customer Service NSW). For current information go to spatial.nsw.gov.au. Spatial Services licenses its [website material](https://www.spatial.nsw.gov.au/copyright) under CC BY 4.0. Some of its own pages give other Creative Commons terms for this imagery, so check them before copying any of it. Only measurements were taken here.
- [The street map](../../../../public/worlds/warrenview/geo.json), under the [ODbL](https://opendatacommons.org/licenses/odbl/1-0/). See [a street of buildings](sources.md#a-street-of-buildings).

## Change it

- [exterior.js](../../../../worlds/warrenview/exterior.js) draws the outside. Openings are `[from, to, sill, head]` along each wall. `lie` gives the height of the footpath.
- [rooms.js](../../../../worlds/warrenview/rooms.js) draws both rooms in the same frame, so a window outside is the same window inside.
- [recipe.js](../../../../worlds/warrenview/recipe.js) holds the views, the light, road paint, power poles and planting.
