# Credits

The Warren View Hotel place is an independent reconstruction. The hotel had no part in it.

## Survey data: `survey/geo.json`

Open Database License 1.0, https://opendatacommons.org/licenses/odbl/1-0/. Anyone who shares this file or a database made from it must keep these credits and the same licence.

- Map: © OpenStreetMap contributors, https://www.openstreetmap.org/copyright
- Buildings: Overture Maps Foundation, from OpenStreetMap and Microsoft ML Buildings
- Streets: Overture Maps Foundation, from OpenStreetMap and TomTom
- Ground: Terrain Tiles (Terrarium). Australia terrain data © Commonwealth of Australia (Geoscience Australia) 2017

Changes made to the data, as its `sources.changes` records: clipped to 1,900 m, converted to local metres (x east, y north), simplified and rounded to 10 cm. Missing building heights and road widths are estimates by rule. Trees are mapped trees plus a random scatter in mapped parks. Ground heights are smoothed.

The file is a byte-for-byte copy of `legacy/public/worlds/warrenview/geo.json`.

## Measurements: `hotel.json`

Lengths and heights taken from photographs and one aerial, listed in [docs/README.md](docs/README.md). None of the photographs or the aerial is in this repository; only measurements were taken from them.

## Lettering

Set in Liberation Sans (SIL Open Font License 1.1), from `crates/wurld-render/fonts`. Every sign, picture and mural is original. There are no beer brands, posters, number plates or people from the photographs.

## Everything else

`place.json`, `hotel.json` and the docs are CC0-1.0, as are the library assets the place uses.
