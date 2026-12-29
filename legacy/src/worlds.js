// Site metadata is small and shared with the globe. Load a recipe only when
// visiting its world, so a generated landscape needs no course or actor assets.
import teven from '../worlds/teven/site.json' with { type: 'json' }
import fernwater from '../worlds/fernwater/site.json' with { type: 'json' }
import warrenview from '../worlds/warrenview/site.json' with { type: 'json' }
export const sites = { teven, fernwater, warrenview }
export const recipes = {
  teven: () => import('../worlds/teven/recipe.js'),
  fernwater: () => import('../worlds/fernwater/recipe.js'),
  warrenview: () => import('../worlds/warrenview/recipe.js'),
}
export const surveySites = Object.values(sites)
  .filter((s) => s.earth)
  .map(({ id, lat, lng, earth }) => ({ id, lat, lng, roads: !!earth.roads }))
