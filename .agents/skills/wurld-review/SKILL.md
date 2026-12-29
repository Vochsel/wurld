---
name: wurld-review
description: Review a WURLD render the way a supervisor would - read the automated QC report, LOOK at the storyboard, contact and review sheets, judge framing, light, motion and continuity, then apply fixes and re-run. Use after every `wurld make`, when asked whether a film or frame is good, or to drive the make, review, fix loop to a clean result.
---

# Review and fix

```sh
wurld review tiny                 # findings by severity, with frame numbers and fixes; exit 1 if any error
wurld review tiny --json          # the same for a program: { summary, findings[], look_at[] }
wurld review tiny --apply         # write the mechanical fixes into overrides/*.json
wurld make tiny                   # redoes only what the fixes touched
```

## 1. Read the findings

Each finding in `qc/qc.json` has `check`, `stage`, `severity` (`error`, `warning`, `note`), `shot`, `frames` [first, last]
in the delivered film, `value` against `threshold`, a `message`, and a `fix`: the `department`, a `suggestion`, and often
a `patch` for `overrides/<department>.json`.

| Check | Means | Fixed in |
| --- | --- | --- |
| `black_frame`, `blown_frame` | almost all pixels crushed or clipped | lighting: exposure patch; or the camera is inside something |
| `noisy_frame` | grain above what the sample count should leave | render: more samples (`wurld-render`) |
| `flicker` | a frame brighter or darker than both neighbours | render samples; fx seeds |
| `camera_below_ground`, `camera_on_ground`, `camera_inside_geometry` | probed in the scene, not guessed | `wurld-camera` |
| `subject_missing`, `subject_out_of_frame`, `subject_occluded` | the named subject is absent, off screen, or hidden | `wurld-camera`, `wurld-animate` |
| `feet_floating`, `feet_sunk`, `feet_sliding` | contact with the ground | `wurld-animate` |
| `line_cross`, `jump_cut`, `screen_direction`, `pacing`, `caption_time` | continuity and rhythm | `wurld-story` |
| `missing_asset`, `missing_place`, `place_error`, `licence` | something a shot uses is absent, does not cook, or has no licence in its `meta` | `wurld-asset`, `wurld-place` |
| `stage_failed`, `unreadable_film` | a stage stopped; its message says why | fix, then `wurld make` resumes |
| `duration`, `duration_mismatch`, `missing_stream` | film length against the brief; picture against sound | story durations; re-run |
| `line_overrun`, `line_overlap`, `key_after_shot`, `voice_missing` | a spoken line cut by the next shot or on top of the last; acting timed after its shot; no Flite | `cast.json`: move `at`, shorten the line, or lengthen the shot |
| `silent`, `loudness`, `peak` | the mix | `wurld-fx` (sound) |

Errors must go. Warnings need a decision: fix, or accept and say why. `--apply` merges every
finding's patch into the override files (exposure adds to what is there) and prints each one; story fixes it leaves to you. Read what it changed.

## 2. Look

Automated checks cannot see taste. Open these with the Read tool, every time:

| Sheet | Ask |
| --- | --- |
| `layout/storyboard.png` (3 panels a shot) | Does each shot show what the brief says? Is the subject the obvious thing in frame? |
| `deliver/contact.png` (the film at a glance) | Do neighbouring shots match in brightness and colour? Does anything repeat? |
| `qc/review.png` (the worst frames, labelled) | Is each finding real? What does the frame actually show? |
| `deliver/poster.png` | Would this still sell the film? |
| single frames in `comp/frames/` | horizon level, lead room in front of a mover, nothing cutting the subject at a joint |

Judge in this order: can I tell what it is; is it lit so the subject reads; is the frame composed;
does it cut with its neighbours; only then noise and polish. Draft quality is noisy and small by design:
do not chase noise at draft, check it at preview.

## 3. Fix the cause, re-run the least

- A fix belongs in the production: `story.json`, `overrides/<department>.json`, `production.json`, a place or an asset. Never edit files under `renders/`.
- `wurld make <id> --shot <shot>` re-renders one shot and writes `comp/shots/<shot>.mp4` and frames; look, then run the whole film.
- Stop when `wurld review` has no errors, every warning is fixed or explained, and the sheets look right. Then raise the quality (`wurld-film`).

## Report

Say what you looked at, what was wrong, what you changed, and what is still weak. Quote findings by
`check`, shot and frames. Attach the contact sheet.
