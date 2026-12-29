---
name: wurld-story
description: Turn a brief into a WURLD story file - beats and shots with places, timing, cameras, captions and transitions - using shot templates (establishing, reveal, follow, dialogue_ots, insert, montage), and check its continuity and pacing. Use when asked to write, storyboard, restructure or retime a film, or when review reports line_cross, jump_cut, screen_direction or pacing.
---

# Write a story

A production's `story.json` is a **treatment**: a story whose shots may name a
`template` and leave the camera to it. `wurld make <id> --stage story` expands it
to a plain story (`story/story.json`), a shot list (`story/shots.md`) and continuity findings.
The plain story format is in [docs/ARCHITECTURE.md](../../../docs/ARCHITECTURE.md), "Stories"; templates in "Pipeline".

```json
{
  "wurld": 1, "id": "tiny", "title": "Tiny",
  "subjects": { "walker": { "heading": 90, "speed": 1.35 } },
  "side": "right",
  "beats": [{ "id": "walk", "title": "A walk", "shots": [
    { "id": "wide", "template": "establishing", "place": "tiny-walk", "subject": "walker",
      "angle": 20, "to_angle": 35, "duration": 1.5, "transition": { "kind": "fade", "seconds": 0.5 } },
    { "id": "beside", "template": "follow", "place": "tiny-walk", "subject": "walker", "from": "side",
      "duration": 2, "captions": [{ "at": 0.2, "duration": 1.6, "text": "Walking east" }] }
  ]}]
}
```

`subjects` says which way each subject faces or travels (compass degrees: 0 north, 90 east)
and how fast. That line is the **action line**; `side` is the side of it the camera keeps to.
A subject is a name given by a `subject` node in the place (`wurld-animate`).

## Templates

| Template | Camera | Arguments (defaults) |
| --- | --- | --- |
| `establishing` | a named `route` or `view` of the place, or a slow arc round `subject` from far off | `from`, `to` (fractions of the route); `angle` 60, `elevation` 14; 5 s |
| `reveal` | starts close on the subject and pulls out to show where it is | `angle` 150, `size` medium, `to_size` extreme_wide; 6 s |
| `follow` | travels with a moving subject, leaving room ahead of it | `from`: `behind`, `side`, `front`; `size` full; 5 s |
| `dialogue_ots` | over the shoulder of `over`, on `subject` | `size` medium; 4 s |
| `insert` | a close detail | `size` close_up, `angle` 45; 1.5 s |
| `montage` | `count` quick held shots at varied sizes and angles; ids `<id>-1` ... | `count` 4, `hours` (one per shot) |

`angle` is measured round from the subject's front on the story's `side`; `bearing` gives a compass
bearing instead. Any template takes `size`, `to_size`, `elevation`, `fov`, and every plain shot
field: `place`, `duration`, `hour`, `weather`, `params`, `time`, `speed`, `captions`, `transition`, `handheld`.
A shot without a template needs a `camera` (`wurld-camera`) or a `route_file`.

**Time.** A templated shot continues the place's clock from the shot before it in the same place,
so a walk carries on across cuts. `"time": 3` starts the place at 3 s instead.

**Characters.** Acting and lines live in `cast.json`, by shot id (`wurld-film`). Leave each line its length plus half a second before the cut, put an anticipation key (a crouch, a breath, closed fists) a quarter second before every big gesture, and keep the camera on one side of the line between two characters so their eyelines stay opposed.

## What makes it cut together

`story/continuity.json` (and `wurld review`) report:

- `line_cross`: two shots of one subject from opposite sides of its line, so it flips direction. Each finding carries the patch that mirrors the camera back.
- `jump_cut`: a hard cut between two shots of one subject under 30 degrees apart and less than two sizes apart. Change the angle, the size, or dissolve.
- `screen_direction` (layout stage, measured on screen): the subject moves left in one shot and right in the next.
- `pacing`: shots under 0.75 s or over 12 s, fades longer than half a shot, every shot the same length.
- `duration`: the film is outside `format.duration` of production.json.

## Method

1. One sentence per beat, then shots. Open wide (`establishing`), go closer, vary size by at least two steps between cuts on one subject.
2. Lengths: establishing 4 to 6 s, action 2 to 4 s, inserts 1 to 2 s. Shorten towards the end of a beat.
3. Captions sparingly, each on screen at least 1.5 s.
4. `wurld make <id> --stage layout`, read `story/shots.md`, LOOK at `layout/storyboard.png`. Repeat until the board reads as the brief.
