// How busy each kind of place is through the day, 0 to 1. Points are [hour, level]; the week and the weather bend them.
const DAY = {
  street: [[0, 0.1], [4, 0.02], [6, 0.18], [8, 0.75], [10, 0.6], [12.5, 1], [15, 0.7], [17.5, 0.95], [20, 0.6], [22, 0.35]],
  traffic: [[0, 0.12], [4, 0.04], [6, 0.35], [8, 1], [10, 0.65], [13, 0.7], [15.5, 0.85], [17.5, 1], [20, 0.5], [22.5, 0.25]],
  parked: [[0, 0.55], [6, 0.5], [9, 0.75], [13, 0.9], [17, 0.75], [20, 0.7]],
  cafe: [[0, 0], [5.8, 0], [7, 0.55], [9, 1], [11, 0.7], [12.5, 0.95], [14, 0.5], [15.5, 0.25], [16.2, 0]],
  restaurant: [[0, 0], [6, 0], [7.5, 0.5], [9.5, 0.4], [11, 0.2], [12.7, 0.9], [15, 0.2], [17.5, 0.4], [19.5, 1], [21.5, 0.6], [23, 0.1], [23.8, 0]],
  bar: [[0, 0.7], [1.5, 0.4], [3, 0], [11, 0], [12.5, 0.25], [15, 0.15], [17, 0.5], [19, 0.7], [21.5, 1]],
  pub: [[0, 0.3], [1, 0], [10, 0], [12.5, 0.7], [15, 0.35], [17.5, 0.8], [19.5, 1], [22, 0.75]],
  lobby: [[0, 0.12], [4, 0.05], [7, 0.5], [9.5, 0.85], [12, 0.45], [15, 0.9], [18, 0.75], [21, 0.4]],
  lounge: [[0, 0.05], [5.5, 0], [7.5, 0.9], [10, 0.4], [13, 0.4], [15.5, 0.35], [18, 1], [20, 0.5], [22, 0.15]],
  gym: [[0, 0.02], [5, 0.1], [6.5, 1], [9, 0.5], [12.5, 0.5], [15, 0.3], [17.8, 1], [20, 0.4], [22, 0.05]],
  pool: [[0, 0], [6.5, 0], [8, 0.2], [11, 0.75], [14, 1], [16.5, 0.7], [18.5, 0.2], [20, 0]],
  spa: [[0, 0], [8.5, 0], [10, 0.7], [14, 1], [18, 0.6], [20, 0]],
  salon: [[0, 0], [8.3, 0], [9.2, 0.5], [11, 0.9], [14, 0.8], [16.5, 0.9], [18.5, 0.3], [19.2, 0]],
  office: [[0, 0], [7, 0.05], [9, 0.85], [12.5, 0.5], [14, 0.9], [17, 0.6], [18.5, 0.1], [20, 0]],
  meeting: [[0, 0], [8, 0], [9.5, 1], [12.3, 0.4], [14, 1], [16.8, 0.6], [18, 0]],
  banquet: [[0, 0.3], [1, 0], [11, 0], [12.5, 0.6], [14.5, 0.1], [18, 0.4], [19.5, 1], [22, 0.8]],
  shop: [[0, 0], [8.5, 0], [10, 0.5], [12.5, 0.9], [15, 0.7], [17, 0.8], [18.5, 0.15], [19.5, 0]],
  bedroom: [[0, 0.9], [6.5, 0.8], [9, 0.25], [13, 0.1], [17, 0.3], [20, 0.4], [22.5, 0.85]],
}
Object.assign(DAY, { marble: DAY.bar, terrace: DAY.bar, grocer: DAY.shop, boutique: DAY.shop, kitchen: DAY.restaurant })
const WEEKEND = { office: 0.05, meeting: 0.1, traffic: 0.8, street: 1.1, bar: 1.15, pub: 1.2, banquet: 1.2, cafe: 1.15, salon: 1.1 }, OUTDOORS = new Set(['street', 'pool', 'terrace'])

// t: minutes since Monday 00:00, or since midnight
export function busy(kind, t, sky) {
  const L = DAY[kind] || DAY.street, h = (t / 60) % 24, i = L.findIndex(([a]) => a > h), a = i < 0 ? L.at(-1) : L[i - 1], b = i < 0 ? [24, L[0][1]] : L[i], k = (h - a[0]) / (b[0] - a[0]), day = Math.floor(t / 1440) % 7
  return Math.min(1, (a[1] + (b[1] - a[1]) * k) * (day > 4 ? WEEKEND[kind] ?? 1 : 1)) * (kind === 'pool' && sky?.temp < 17 ? 0.15 : 1) * (OUTDOORS.has(kind) ? 1 - 0.7 * Math.min(1, (sky?.rain || 0) + (sky?.snow || 0)) : 1)
}

// What differs from country to country: which side people drive on, and what's on the road.
const PAINT = ['#f4f4f1', '#e4e6e6', '#c4c8ca', '#8d9396', '#4b5054', '#25282b', '#25282b', '#35506e', '#8d2f2b', '#5f6f5c', '#c9b48e']
const REGION = { TH: { left: true, paint: [...PAINT, '#e0559a', '#e0559a', '#4f9d55', '#f0c22e', '#e8772e'], kinds: { hatch: 2, sedan: 5, suv: 2, ute: 4, van: 2 } }, AU: { left: true, paint: PAINT, kinds: { hatch: 4, sedan: 2, suv: 5, ute: 2, van: 1 } }, US: { left: false, paint: PAINT, kinds: { hatch: 1, sedan: 4, suv: 5, ute: 4, van: 1 } } }
const LEFT = new Set(['AU', 'NZ', 'GB', 'IE', 'TH', 'JP', 'SG', 'MY', 'ID', 'IN', 'HK', 'ZA', 'MT', 'CY', 'FJ', 'LK', 'NP', 'KE', 'MU', 'MO', 'BD', 'BN', 'PK'])
const CODE = { Australia: 'AU', Thailand: 'TH', 'United States': 'US', USA: 'US', 'United States of America': 'US', 'United Kingdom': 'GB', 'New Zealand': 'NZ', Singapore: 'SG', Japan: 'JP', Malaysia: 'MY', Indonesia: 'ID', India: 'IN', Ireland: 'IE', 'South Africa': 'ZA', 'Hong Kong': 'HK', Fiji: 'FJ', 'Sri Lanka': 'LK', Nepal: 'NP', Kenya: 'KE', Mauritius: 'MU', Malta: 'MT', Cyprus: 'CY' }
export const region = (country) => { const c = CODE[country] || country || 'US'; return REGION[c] || { ...REGION.US, left: LEFT.has(c), kinds: { hatch: 4, sedan: 3, suv: 4, van: 1 } } }
