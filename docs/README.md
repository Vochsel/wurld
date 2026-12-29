# Teven in the renderer

[Open the interactive comparison](index.html) after downloading the repository, or [open it on the local development server](http://localhost:5173/docs/). Choose **Watch all nine** for the full film. Use the numbered buttons below the player to jump between holes. Drag the divider or use the arrow keys to compare each pair of stills. The stills below show the **earlier render on the left** and **the revision on the right**. Both sides are computer graphics. The five private reference photographs stay outside this gallery.

## From the second green to the creek

![Second green with morning light, longer shadows and newly planted creek banks](home-pair.jpg)

The low sun catches the edges of the trees. The [film](../README.md#render-the-film) opens above the valley and descends through clouds to the first tee. The flight along the second starts at **0:35**.

![Bridge from creek level before and after the bank, stone and reflection work](creek-pair.jpg)

At **1:05**, look under the arch for the reflection of its underside. A second camera reflects the scene about the dominant stretch of water. The local wave field bends that image and the view of the bed. The approximation is strongest along a single reach. Try tapping [the creek](http://localhost:5173/?view=creek&hour=9.54&weather=clear) and pressing **M**.

## Leaves, distance and turf

![Treeline from a distance with finer, more continuous crown silhouettes](hill-pair.jpg)

Crown density, transmitted sunlight and branch shadows change with distance. The renderer keeps the major forks when it changes tree detail. Far hills still use a cheaper representation.

![A flowering branch with small paired leaflets and a shallow depth of field](canopy.jpg)

Try the [flowering branch](http://localhost:5173/?view=canopy&hour=9.65) in the viewer. The optional `leaves` take moves the focus through the leaflets to the flowers. The geometry, growth and wind are procedural.

![The same low camera looking across a bank of grass in two versions](knee-pair.jpg)

The blades and the colour visible between their roots share the same wear, moisture and mowing patterns. At **1:26**, look for variation in height, direction and leaf colour across the slope.

## A round of golf

![Two versions of the first drive at the top of the backswing](tee-pair.jpg)

The first drive uses the supplied Mixamo setup and swing. Watch from **0:18**. The backswing takes 0.90 seconds and the downswing takes 0.30. The camera passes the golfer at impact, **0:20.50**, and follows the ball all the way to the green. Both hands share one grip. The pitch on the eighth at **2:32.84** uses a different recording. [Rebuild the characters and motion](../.agents/skills/wurld-worlds/references/people.md).

![Four walking golfers following new paths with reworked carts and clothing](golfers-pair.jpg)

The walking group crosses the sixth at **1:41**. The film reuses six fictional golfers across the round. The polo sleeves, seams and creases follow the players’ poses. Hair, fabric and hand contact can still show intersections at close range.

## The clubhouse and the ninth

![Clubhouse seen from the course with a glazed shop, bar and open terrace](house-pair.jpg)

From the green, the shop is inside the glazed section on the right. The bar stands to its left and the covered outdoor tables are farther left. The shop fittings and room depths are estimates.

![The ninth green seen from the shelter of the terrace in rain](terrace.jpg)

Open [the terrace in rain](http://localhost:5173/?view=terrace&hour=12.56&weather=passing&at=42). Try the `shower shelter proshop` sequence in [a separate render](../.agents/skills/wurld-worlds/references/film.md#choose-the-edit) to hear the difference between the roof and the shop glass. The wet ground collects water in depressions. Puddle reflections approximate the sky and crowns and omit moving people.

![The shop and bar lit from within at evening](clubhouse.jpg)

The ninth begins at **2:38**. The ball drops at **2:56.32**. The camera returns to the clubhouse at **3:00**. [Read the field notes](../.agents/skills/wurld-worlds/references/teven.md) for the placement evidence, camera fits and remaining uncertainty.

## Repeat the views

Start the viewer with `npm run dev` at the repository root. In another terminal run the following commands.

```sh
SIZE=1696x954 FRAMES=20 Q='&quality=high' npm run shot -- shots/review home tee golfers house \
  'creek=72.15,1.05,147.22,65,.85,139,57,9.54' \
  'hill=61,19,-26,179,14,-129,24,8.4' \
  'canopy=42.981,6.554,135.71,44.013,6.438,136.275,36,9.65'
SIZE=1696x954 FRAMES=20 Q='&quality=high&fstop=0' npm run shot -- shots/review \
  'knee=-24,.23,-123,-38,.23,-144,55,10.62'
```

See [all controls](../README.md#controls), [data and asset credits](../public/credits.html) and the [source catalogue](../.agents/skills/wurld-worlds/references/sources.md).
