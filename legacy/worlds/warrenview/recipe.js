// The Warren View Hotel, a corner pub in Enmore, for the venue renderer in src/kit.
// The outside is in exterior.js, its two rooms in rooms.js, and the streets around it in public/worlds/warrenview/geo.json.
// Positions here are metres [east, north] of the map pin. place() turns the pub's own frame, along and in from its front wall, into that.
import * as pub from './exterior.js'
import { ROOMS } from './rooms.js'

const { place } = pub
const across = (pose) => ({
  ...pose,
  eye: [...place(pose.eye), pose.eye[2]],
  aim: [...place(pose.aim), pose.aim[2]],
})

// What src/kit/venue.js needs to build it.
export const venue = {
  note: 'The Enmore Road front was measured from a photo of December 2026. The other street’s side is from a 2017 photo, and the roof and the garden’s plan from an NSW Government aerial. Teddy’s bar was measured from its photos; the public bar is by eye. Stairs, kitchens, toilets, the rooms at the back and what’s in the garden are guesses, and the neighbours are only roughly right.',
  own: {
    at: pub.AT,
    turn: pub.TURN,
    cuts: [1.68, 5.68], // the heights it's sliced at to look down into each floor
    shell: pub.shell,
    yard: pub.yard,
    clear: [pub.GROUNDS, pub.NEXT],
  },
  ring: pub.UP.map(place),
  lie: pub.lie,
  rooms: ROOMS,
  look: [{ wall: '#7a8d59', glass: '#6f7f86', cell: [3, 4], pane: [0.3, 0.7, 0.15, 0.65], roof: '#a4553a' }],
  evening: pub.EVENING,
  trees: { plane: 3, paperbark: 3, gum: 2, broad: 2, fig: 1 },
  grow: 0.76,
  extra: (kit, { plants }) => plants.push(...pub.PLANTS),

  // Enmore Road is a little narrower than the map says. Its speed limit is painted in both
  // lanes heading out of town, and its power poles are on the hotel's side.
  roads: [[-2, -35, 10]],
  marks: [-11.25, -14.35].map((q) => ({
    text: '50',
    at: place([-6.5, q]),
    turn: ((pub.TURN + 90) * Math.PI) / 180,
    w: 2.2,
    h: 2.9,
  })),
  poles: [place(pub.FAR), [...place(pub.POLE), 'lone'], [-1, 10]],
  kerbside: pub.KERBSIDE,
}

// A Saturday, late enough for the bar to be open and early enough for the sun to be on the front.
export const start = { day: '2026-12-19', offset: 11, zone: 'Australia/Sydney', hour: 11 }

// A room opens with its ceiling off. A pose is a fixed camera, with heights above the ground floor.
export const views = () => ({
  places: [
    { key: 'hotel', name: 'The hotel' },
    { key: 'mainbar', name: 'Public bar', room: 'mainbar', facts: 'Street level' },
    { key: 'teddys', name: 'Teddy’s', room: 'teddys', facts: 'Upstairs' },
    {
      key: 'street',
      name: 'Across the road',
      pose: { eye: [7.81, -37, -0.75], aim: [-10.99, -13.62, 4.56], fov: 56.8 },
    },
    {
      key: 'corner',
      name: 'Stanmore Road corner',
      pose: across({ eye: [33, -12, 1.9], aim: [14, 2, 3], fov: 50 }),
    },
    {
      key: 'road',
      name: 'Along Enmore Road',
      pose: across({ eye: [-24, -8, 1.7], aim: [0, -14, 3.4], fov: 55 }),
    },
  ],
  stops: [],
})
