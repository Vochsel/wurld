// What people come to do, in order, and how that changes through the day. Steps a place has nothing for are skipped, so any furnished room can use any plan.
// sit: any seat. table, bar, soft: that kind of seat if there is one. back: the seat they had before. mill: a wander. Anything else is a kind of seat or something to use, by name.
import { busy } from './hours.js'

const DINE = [['order', 'table'], ['table'], ['look', 'table', 'mill']], GOODS = ['browse', 'pick', 'fold', 'browse', 'pick'], FIT = ['press', 'curl', 'swing', 'stretch', 'run', 'bike']
const some = (L, n, r) => { const a = [...L], o = []; while (o.length < n && a.length) o.push(...a.splice(Math.floor(r() * a.length), 1)); return o }
const PLAN = {
  // quick coffees to go before work, long sits later
  cafe: (h) => (h < 9.5 ? [['order', 'mill'], ['order', 'mill', 'look'], ['order', 'sit'], ['order', 'sit']] : h < 15 ? [['order', 'sit'], ['order', 'sit', 'look'], ['look', 'order', 'sit']] : [['order', 'sit'], ['order']]),
  restaurant: (h) => (h < 10.5 ? [['table', 'buffet', 'back', 'buffet', 'back'], ['buffet', 'table'], ['order', 'table']] : h > 17 ? [['order', 'bar', 'table'], ...DINE] : DINE),
  bar: (h) => (h < 17 ? [['order', 'sit'], ['bar']] : [['order', 'bar', 'order', 'back'], ['soft', 'order', 'back'], ['bar', 'mill', 'back'], ['order', 'mill', 'sit']]),
  // checking out in the morning, in during the afternoon, meeting people at night
  lobby: (h) => (h < 11 ? [['soft', 'order', 'mill'], ['order'], ['sit', 'look']] : h < 18 ? [['order', 'soft', 'look'], ['order', 'mill'], ['soft']] : [['soft', 'look', 'back'], ['mill', 'soft']]),
  lounge: (h) => (h < 11 ? [['buffet', 'table', 'buffet', 'back'], ['table', 'buffet', 'back']] : h > 16 ? [['buffet', 'soft', 'buffet', 'back'], ['order', 'soft'], ['look', 'sit']] : [['soft', 'look', 'back'], ['table'], ['pick', 'soft']]),
  gym: (h, r) => [['stretch', r() < 0.6 ? 'run' : 'bike', ...some(FIT, 2, r), 'stretch'], [...some(FIT, 3, r)], ['bike', 'stretch'], ['run', 'press', 'curl']],
  spa: () => [['order', 'sit', 'lie', 'back'], ['sit', 'lie'], ['order', 'pick', 'sit']],
  salon: () => [['order', 'sit', 'wash', 'style', 'order'], ['order', 'style', 'pick', 'order'], ['wash', 'style', 'order']],
  boutique: (h, r) => [[...some(GOODS, 2, r), 'mirror', 'order'], [...some(GOODS, 3, r)], [...some(GOODS, 1, r), 'mirror', ...some(GOODS, 1, r), 'order']],
  office: () => [['sit', 'mill', 'back'], ['sit']], banquet: (h) => (h > 17 && h < 19 ? [['mill', 'mill', 'table'], ['look', 'mill', 'table']] : [['table'], ['table', 'mill', 'back']]),
  pool: (h, r) => [['recline', 'swim', 'back', 'bar', 'back'], ['swim', 'recline', 'swim'], ['recline', 'bar', 'back', 'swim'], ['table', 'swim', 'back'], ['bar', 'recline']],
  bedroom: () => [['sit', 'lie'], ['lie']], kitchen: () => [[]],
}
Object.assign(PLAN, { pub: PLAN.bar, marble: PLAN.bar, terrace: PLAN.restaurant, grocer: PLAN.boutique, shop: PLAN.boutique, meeting: PLAN.office })
export const plan = (kind, t, rnd) => { const L = (PLAN[kind] || PLAN.lobby)((t / 60) % 24, rnd); return [...L[Math.floor(rnd() * L.length)]] }

// How a place's day runs for its staff: setting up before the doors open, then quiet or busy, then clearing up after the last guest
const DOORS = new Set(['cafe', 'restaurant', 'bar', 'pub', 'marble', 'terrace', 'lounge', 'salon', 'spa', 'boutique', 'grocer', 'shop', 'banquet', 'pool', 'gym'])
export function phase(kind, t, sky) {
  const k = busy(kind, t, sky); if (k > 0.03) return k < 0.3 ? 'quiet' : 'busy'; if (!DOORS.has(kind)) return 'quiet'
  return busy(kind, t + 70, sky) > 0.05 ? 'open' : busy(kind, t + 10020, sky) > 0.05 ? 'close' : 'shut'  // 10020 minutes on is an hour ago, a week later
}
// jobs besides their own station: more likely ones repeated
export const CHORES = { open: ['wipe', 'wipe', 'water', 'sweep'], close: ['wipe', 'wipe', 'sweep', 'sweep'], quiet: ['wipe', 'wipe', 'water', 'sweep'], busy: ['wipe'], shut: ['sweep'] }
// mornings are coffee and pastries even where dinner is served
export const course = (lay, t) => { const h = (t / 60) % 24; return (lay === 'dine' || lay === 'pub') && h > 5 && h < 11 ? 'cafe' : lay === 'bar' && h > 5 && h < 11.5 ? 'quiet' : lay }
