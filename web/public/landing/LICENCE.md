# WURLD renders and the landing page

The five JPEGs in `explore/stills/` come from `legacy/docs/`. WURLD’s Three.js renderer
made the three panoramas, the poinciana and the view of the ninth in rain. The scenes
use the data listed in [the Three.js viewer credits](../explore/credits.html).

The WebP files in this folder were made from scripts and graphs in `library/`. The Teven image
uses the survey data credited below. The other pictures are released under CC0 1.0.

| File | Source |
| --- | --- |
| `oak-poster.webp` | `wurld render library/places/landing-oak/place.js --size 1600x900 --samples 40`, the CPU path tracer, default camera |
| `fernwater.webp` | `library/places/fernwater` |
| `oak-crown.webp` | `library/assets/plant/english-oak.json` |
| `teddys.webp` | an interior study built from the library's building parts |
| `teven.webp` | `library/places/teven/place.json`, bridge camera, WebGPU at high quality. [Map, elevation and canopy data credits](../credits.html#teven). |
| `warrenview.webp` | `library/places/warrenview` |
| `redwall.webp` | `library/places/redwall` |
