# Finding and preparing source material

Checked 28 December 2026. See [Teven](teven.md) for the working survey, site links and flight measurements. The [viewer credits](../../../../public/credits.html) travel with a production build. Keep those credits in sync with data actually used.

## Survey a location

| Question | Where to look | What to record |
| --- | --- | --- |
| What features belong here? | The operator’s site, scorecards, course maps, photos and uncut flyovers. Compare [OpenStreetMap](https://www.openstreetmap.org/) and [Overpass Turbo](https://overpass-turbo.eu/) with ground-level evidence. | Centre, bounding box, capture date, original feature IDs, units, discrepancies and rights. An OSM tag can describe an earlier use. |
| How high is the ground? | For Australia, use [ELVIS](https://elevation.fsdf.org.au/), [Geoscience Australia elevation](https://www.ga.gov.au/scientific-topics/national-location-information/digital-elevation-data) and the [5 m LiDAR WCS record](https://ecat.ga.gov.au/geonetwork/srv/api/records/22be4b55-2466-4320-e053-10a3070a5236). Prefer bare-earth elevations when constructing terrain under trees. | Horizontal and vertical datum, cell size, capture date, units, fill mask, custodian and licence. The Teven bake requests WCS 1.0.0 coverage 1 in EPSG:4283, longitude first. |
| Where can coarse elevation fill gaps? | [Terrarium tiles on AWS](https://registry.opendata.aws/terrain-tiles/), [regional attribution](https://github.com/tilezen/joerd/blob/master/docs/attribution.md). The baker reads zoom 13 in Web Mercator. | Decode metres as `256*R + G + B/256 - 32768`. Check seams against the local DEM. Resolution and original provider vary by country. |
| Where do trees grow? | [WRI and Meta high resolution canopy height](https://registry.opendata.aws/dataforgood-fb-forests/) and [source repository](https://github.com/facebookresearch/HighResCanopyHeight). The baker uses the v6 height raster and a zoom 9 quadkey. | Smooth locally before finding maxima, suppress nearby peaks and sample extra trees under continuous canopy. Use multiple views to resolve gaps, hedges and trees that have been removed. |
| What covers the land? | [ESA WorldCover 10 m, 2021 v200](https://doi.org/10.5281/zenodo.7254221). | Preserve categorical labels with nearest-neighbour resampling. Check the 3° tile boundary. Use the 2021 product for broad context, then resolve recent work from site evidence. |

The mapping layer uses [OpenStreetMap data under ODbL 1.0](https://www.openstreetmap.org/copyright). Preserve the attribution, original IDs and a copy or link to the adapted vector database. The Australian WCS record, canopy product and WorldCover release above specify [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Record changes such as reprojection, resampling, peak extraction and procedural infill. Verify the individual terms of any replacement raster.

### Find features

Load a small box in Overpass Turbo. For Teven use the following query. Coordinates in an Overpass bounding box run south, west, north, east.

```overpass
[out:json][timeout:60];
(
  nwr["golf"](-28.811,153.479,-28.802,153.489);
  way["waterway"](-28.811,153.479,-28.802,153.489);
  way["building"](-28.811,153.479,-28.802,153.489);
  way["highway"](-28.811,153.479,-28.802,153.489);
);
out body geom;
```

Inspect nodes, ways and relation members. In the local JSON, `p` is a point, `l` is a line or polygon boundary and `rings` contains outer member lines. The importer preserves selected tags, including `golf`, `ref`, `par` and `waterway`. Resolve multipolygon holes and broken member chains before using those relations for ground masks. Source IDs can change. Inspect the result before replacing the cached extract.

### Bake in a review folder

```sh
uv run --python 3.13 tools/bake-geo.py teven --output .cache/review/teven
diff -rq public/worlds/teven .cache/review/teven
```

Omit `--output` to update the world. Input files are cached under `.cache/<id>/`. Use a new `--cache` directory when moving the centre or changing the span. Pass `--offline` for a repeat run with a populated cache. The Python dependencies must also be installed or cached by uv. For another region choose `--terrain-only` to skip the Australian service or `--dem /path/to/elevation.tif` to read an authorised local, single-band raster in metres. Both options still use the outline, canopy and land-cover sources.

The near and far grids are square and centred. A 1,600 m near span and 9,600 m far span suit the current renderer. The canopy and WorldCover downloads each use one source tile around the centre. Near a boundary, check for a straight seam or empty coverage and mosaic adjacent tiles before accepting the bake. A flat building roof in a surface model can produce a false hill. Check the creek profile in section before placing a bridge.

### A street of buildings

A venue’s map comes from [Overture Maps](https://docs.overturemaps.org/guides/buildings/), OpenStreetMap and Terrarium terrain tiles. The Warren View’s was downloaded on 26 December 2026.

- Overture’s buildings combine OpenStreetMap with Microsoft ML Buildings. Its streets combine OpenStreetMap with TomTom. Both themes are published under the [ODbL](https://opendatacommons.org/licenses/odbl/1-0/), and the local copy keeps that licence. Record which sources appear in the clipped area, since they differ by region.
- Few houses have a height. About half the buildings around the Warren View do. The rest use the number of floors or the size of the outline.
- Roads carry a class, not a width. Compare the class width with an aerial or a photograph, and correct it in the recipe’s `roads`.
- Terrain tiles include roofs and trees where the source is a surface model. Smooth them, then check the slope of the footpath against a photograph taken at street level.
- Publish the adapted map with its credits inside it, in `sources`. Remove any identifiers that belong to another application.

## Earth and satellite mosaics

1. Start with NASA Earth Observatory’s [December Blue Marble](https://science.nasa.gov/earth/earth-observatory/blue-marble-next-generation/base-topography-bathymetry/), [GEBCO topography and bathymetry](https://science.nasa.gov/earth/earth-observatory/blue-marble-next-generation/topography-bathymetry-maps/) and [Black Marble night lights](https://science.nasa.gov/earth/earth-observatory/earth-at-night/maps/). Select the 500 m tile that contains the whole regional footprint. A tile seam needs adjacent inputs. The cloud layer derives from [Solar System Scope](https://www.solarsystemscope.com/textures/) under CC BY 4.0.
2. Find cloud-free daylight scenes via [Earth Search STAC](https://earth-search.aws.element84.com/v1). Review the visual asset over the actual place, its water, hills and adjacent tiles. The [Sentinel-2 L2A COG collection](https://registry.opendata.aws/sentinel-2-l2a-cogs/) supplies true-colour imagery (TCI) and scene classification (SCL). Prefer similar dates, seasons and light. A low tile-wide cloud score can hide one cloud over the site.
3. Add the clearest adjacent tile IDs under `earth.data` in order of preference. Add coverage for the wider region to `earth.wide`. The globe baker also reads [Copernicus DEM GLO-30](https://registry.opendata.aws/copernicus-dem/). Preserve the product-specific notices in the credits.
4. Render the return trip from orbit. Check shorelines, tile edges, sea masks, inverted axes, changing resolution and colour continuity where the generated scene takes over.

This search returns the acquisition used at the centre of Teven. STAC bounding boxes run west, south, east, north.

```sh
curl -fsSL --get https://earth-search.aws.element84.com/v1/search \\
  --data-urlencode 'collections=sentinel-2-l2a' \\
  --data-urlencode 'bbox=153.47,-28.82,153.50,-28.79' \\
  --data-urlencode 'datetime=2024-08-27T00:00:00Z/2024-08-28T00:00:00Z' \\
  --data-urlencode 'limit=5'
uv run --python 3.13 tools/bake-earth.py teven --output .cache/review/earth
```

The default build creates the region (1,228.8 km), area (262.144 km), district (81.92 km), detail (24.576 km) and terrain maps. Build the region before the area in the same output folder. `--layers global` separately rebuilds day, relief and clouds shared by every site. The original rasters can be large. `--cache` changes the default `.cache/earth` folder. `--offline` requires cached inputs. Leave `earth.roads` unset unless the optional road-light data is available. The five site filenames share the first eight characters of the site ID.

## Cameras and geometry from video

Locate the original video through the operator’s course page and browser media requests. Check permitted uses and obtain permission for additional photography, drone access or redistribution where applicable. Keep approved inputs, extracted stills, sparse models and diagnostic mosaics in ignored storage. A public URL alone says nothing about redistribution rights.

Use [FFmpeg](https://ffmpeg.org/ffmpeg.html) and [ffprobe](https://ffmpeg.org/ffprobe.html) for stream metadata and evenly spaced frames. Split edited films at hard cuts. Keep the original raster and record any crop or rescale. Prefer a steady lens, overlapping views and lateral parallax. Water, moving leaves, repeated grass and zooms are poor controls.

- [COLMAP](https://colmap.github.io/) and [PyCOLMAP](https://colmap.github.io/pycolmap/) implement the working sparse reconstruction. Validate the recovered lens, every registered frame, terrain residuals, flight speed and independent landmarks. See [the nine-hole workflow](teven.md#rebuild-the-camera-guides).
- [VGGT](https://github.com/facebookresearch/vggt) is an optional feed-forward experiment on short, overlapping sequences. Compare scale drift and held-out projections with COLMAP. Check the selected checkpoint’s terms and hardware requirements first.
- [Nerfstudio dataset preparation](https://docs.nerf.studio/quickstart/custom_dataset.html) and [Splatfacto](https://docs.nerf.studio/nerfology/methods/splat.html) are options for a separate, authorised view-synthesis reference. Hold out whole stretches of video to check disocclusions. A single corridor sees few sides of a tree. Assess baked lighting, motion artefacts, memory and licensing before any distribution. Wurld ships generated, relightable geometry and no learned scene weights.

## Living things

- [The Australian Museum](https://australian.museum/learn/animals/birds/great-egret/) describes the great egret. Compare the [Cornell field marks and silhouette](https://www.allaboutbirds.org/guide/Great_Egret/id) and [flight behaviour](https://www.allaboutbirds.org/guide/Great_Egret/overview) with the procedural wings, neck, legs and bank angle. A [Richmond River record](https://ozcam.ala.org.au/occurrences/a63d0d11-b47a-41af-a48a-7fcb5bf83174) supports regional plausibility. The two birds and their route over the second are illustrative. Check the rig in `src/engine/wildlife/egret.js` and the placement in `worlds/teven/birds.js` against the camera rails, crowns and wires.
- Follow [people and motion](people.md) to fit a clothed actor, generate a face, prepare movement data or reproduce the golf actions. Sources include MakeHuman community graphics, Microsoft Rocketbox, the CMU Graphics Lab and Adobe Mixamo. Keep licences for the rig and for any downloaded clothing alongside the assets.
- To identify vegetation, compare the habit, branching, local climate, bark, season, leaf arrangement, flower and fruit in several frames. [PlantNET](https://plantnet.rbgsyd.nsw.gov.au/cgi-bin/NSWfl.pl?lvl=sp&name=Delonix~regia&page=nswfl) and the [Naturalis description of Delonix regia](https://caesalpinioideae.linnaeus.naturalis.nl/linnaeus_ng/app/views/species/nsr_taxon.php?cat=TAB_DESCRIPTION&id=91861) are useful for the spreading flame tree near the ninth. Treat species inferred from silhouettes as estimates. Use field guides for morphology and proportions. Generate the geometry and maps locally.
- `plants/grow.js` constructs branching, `plants/leaves.js` produces atlases and `tiles.js`, `turf.js` and `grass.js` control soil, turf and blades. Confirm the species and maintenance practice with the operator before setting blade length, mowing direction and seed heads. Compare a close shot with a distant strip of the same grass. Include a tree shadow, foot traffic and a low sun angle.

## Atmosphere, surfaces and moving water

- Use the WMO Cloud Atlas to distinguish [growing cumulus](https://cloudatlas.wmo.int/cumulus-mediocris.html), [nimbostratus](https://cloudatlas.wmo.int/en/explanatory-remarks-nimbostratus.html) and [high cirrus](https://cloudatlas.wmo.int/en/explanatory-remarks-and-special-clouds-cirrus.html). Compare the base, breaks in the deck and visibility under precipitation with [Australian storm photography](https://www.australiasevereweather.com/photography/nimbostratus/nimbostratus_cloud0085.html). Record the direction of sunlight and the local date, hour and lens. Work in `clouds.js`, `sky.js`, `mist.js` and `conditions.js`. Use one moving weather field for the visible sky, light probe, shadows, ground, water and listener.
- [Real-time Simulation of Large Bodies of Water with Small Scale Details](https://matthias-research.github.io/pages/publications/hfFluid.pdf) and the [SIGGRAPH 2010 real-time rendering course](https://www.realtimerendering.com/advances/s2010/index.html) offer starting points for simulation and flowing normals. Check `water.js` and the modules it imports for the specific implementation. Test a stationary leaf on the bank against debris advecting down a bend, the reflected trunk, the refracted stream bed and an expanding disturbance.
- [Real-time Realistic Rendering and Lighting of Forests](https://diglib.eg.org/items/9de7c594-877a-4d97-a2e0-bcab5acb10bf) discusses how a canopy interacts with the sun and sky at different scales. Review the ridge in a moving shot, including a side view through overlapping crowns. Check silhouette breakup, hue continuity, self-shadow and changes in brightness as crowns recede to a few pixels.
- [Three.js](https://threejs.org/docs/) supplies the renderer. Pin the version because the engine patches shader chunks. Read `src/engine/shared.js`, `light.js` and `post.js` before changing lighting, shadow filtering or temporal reconstruction. `masonry.js` shapes individual stones. Inspect roughness, erosion and dirt at water level before changing the overall grade.
- Follow [film and sound](film.md) for camera moves, the original effects library, audio cues, chapter metadata, production and review. Archive an edit list beside each movie so that effects and timing can be revisited independently.
