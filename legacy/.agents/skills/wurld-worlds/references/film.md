# Recording a Wurld film

Run from the project root after `npm ci`. Use a WebGL 2 browser, FFmpeg with libx264 and AAC, ffprobe and uv. The [browser helper](../../../../tools/browser.mjs) starts a separate Chrome profile. Set `CHROME` to its executable if needed. The recorder builds the site and serves that build locally. Keep `dist/` intact throughout capture. Use a separate output directory for any other build.

## Choose the edit

```sh
# Check the opening and the moving ball
SIZE=1280x720 FPS=30 SAMPLES=4 npm run film -- shots/review.mp4 descent drive first
npm run check:film -- shots/review.mp4 --drive

# All nine holes, 2560 × 1440, 30 fps, with resumable sections
FILM_CACHE=.cache/film SAMPLES=6 npm run film -- shots/teven-2k.mp4
npm run check:film -- shots/teven-2k.mp4 --drive --pitch

# Walking group, pitch, putt and celebration
SIZE=960x540 FPS=10 SAMPLES=2 npm run film -- shots/finish.mp4 walk eighth chip return cup roll salute

# A single survey track in clear weather
SIZE=1920x1080 FPS=24 Q='&hour=16.25&weather=clear' npm run film -- shots/path.mp4 4

# A generated valley
Q='&world=fernwater&seed=7921' npm run film -- shots/valley.mp4
```

Pass [take names](../../../../tools/tour.mjs) in playback order. Use `arrival`, `crossing`, `leaves`, `shower`, `shelter` and `proshop` for optional inserts. A number follows the corresponding survey route. An empty list selects the Teven edit or another world's home route. Use `Q='&people=0'` to leave the actor scenes out of the default edit. `TITLES=0` omits the location and hole cards. Use `SFX=0` for both capture and verification of a silent film. Choose even pixel dimensions and positive integer frame and sample counts.

## Cue the nine-hole edit

At 30 fps the default edit has 20 sections, 11 chapters and 5,914 frames, lasting 197.133 seconds. Times here are in seconds from the opening frame. Use the movie's adjacent `.mp4.json` instead of these numbers after changing the edit, frame rate or cast. Each section starts at `start / rate`. The event offsets in `impact`, `drop`, `turf` and `splash` are relative to that section.

| Start | Take | Check |
| ---: | --- | --- |
| 0 | `descent` | Clouds over the valley at local hour 7.22, then one move down to the tee |
| 19.333 | `drive`, `first` | Strike at 20.503 as the camera passes, ball flight and turf contacts at 30.140 and 31.072 |
| 34.933 | `creek` | Second, downstream |
| 52.633 | `third`, `ripple` | Third, then a disturbance below the bridge at 65.733 |
| 68.600 | `fourth`, `grass` | Centre of the fairway, then the grass at 85.300 |
| 88.767 | `fifth` | Over the rise |
| 100.367 | `walk`, `sixth` | Four moving players and their trolleys, then the sixth |
| 122.600 | `seventh` | Low afternoon sun across the valley |
| 140.200 | `eighth`, `chip` | Fly up to the golfer. Strike at 152.840 |
| 157.967 | `return`, `cup`, `roll`, `salute` | Ninth. Putt at 174.217, drop at 176.317 and the player's response |
| 180.067 | `house`, `last` | Bar, terrace and glass shop, rising over nine to the valley in a single move |

## Place a camera and match the action

- [The planner](../../../../src/engine/film.js) quantises durations to whole frames before joining takes. Set a decimal local `hour`, a `weather` preset when needed and a simulation `clock` in seconds. Query overrides take priority. Use `simTime` from the edit to reproduce the world phase on a joined move. The drone videos supply geometric evidence. All pictures are rendered in the 3D world.
- Use a named `place` or explicit `eye` and `aim` with heights above the floor and vertical `fov` in degrees. A `slide` gives east, up and south travel in metres, the fraction of the move applied to the aim and the fraction of the take at which the camera reaches the reference pose. Use `fly: [hole, from, to]` with normalised route positions. A cubic `path` uses absolute xyz control points.
- [The Teven director](../../../../worlds/teven/film.js) matches positions and velocities across the opening, eighth and ninth moves when the adjacent weather and hour agree. Request `drive first` together for the featured flypast. Add `descent` before them for the opening through [valley cloud](../../../../src/engine/valley-cloud.js). The director fits this path with the Fairway cast. The interactive Earth transition is separate.
- The [player clock](../../../../src/engine/players/mocap.js) stays at recording speed through the downswing and follow-through. Apply `driveTime` only to the [ball trajectory](../../../../src/engine/ball.js) after impact and to its tracking camera. At 30 fps the strike falls inside the exposure of frame 615, counting from zero. Filter position and aim direction separately, use the ball for focal distance and let the ball bounce within the frame. Keep its true radius. Check the take from several frames before impact through both bounces.
- Record `eighth chip` together. The camera moves over the player's shoulder and narrows its field of view to 20.8° as the pitch rises. The director filters the aim at 60 Hz and lets the ball bounce across the picture. Earlier poses can sample the start of the pitch at negative times. Check this handoff, both bounces and the transition back to the wider green. The [camera tests](../../../../tests/film.test.mjs) check the framing at several frame rates.
- To inspect the final putt closely, render `roll` alone. The ball rotates with its travel, rolls around the cut edge and falls under gravity. The model assumes a uniform sphere and a fixed entry speed. Keep the radius and depth in [ball.js](../../../../src/engine/ball.js) consistent with [the liner mesh](../../../../src/engine/build.js). The sound cue is contact with the bottom. The [putting test](../../../../tests/fairway.test.mjs) checks the edge, flagstick, liner and rebound.
- The [recorder](../../../../tools/film.mjs) samples each continuous move at about 4 Hz including its endpoints for `W.prepareFilm`. Keep the tree, ground, people and shadow selections stable for the move. Review silhouettes at the far cascade and where grass meets bare patches. The distant canopy and shadows are approximations. Check frames between the planning samples too.
- Request `house last` together to move continuously from the terrace out over the ninth green. Keep their hour and weather equal. The lens opens from 37.6° to 49° as the camera rises. Check the narrow roof seams, the shop entrance, both stairs and the tree shadows on the fairways as the view widens.
- At a cut the renderer settles the sky, waits for people and clears temporal history. Inside a move it carries the simulation forward. The incoming `blendIn` frames overlap the preceding camera's moving `blendOut` tail. Those frames count once. For a split stroke, derive the second clock from the actual frame count.
- The shutter normally spans half a frame. It tightens at the tee, on the pitch's launch and landing, and in the close view of the cup. The default is eight exposures per frame. With `SAMPLES=6` the recorder uses 12 samples in the backswing, 24 from the downswing past the nearest branches, 18 through the first seconds of flight and around the pitch, 24 at the cup and 12 as the camera clears the clubhouse roof. Values below three turn off these increases.

## Replay the first drive in the viewer

Open [the first hole](http://localhost:5173/?hole=1&fly) or [Tee shot](http://localhost:5173/?view=tee) and press **Follow ball**. The first 1.55 seconds lead directly to impact. Drag the time slider during the flight. Only this action should seek or pause. Check that the other groups and weather keep moving, a scrub produces no strike sound, and the ball stays in focus. Skip to hole 2 or leave the flight to release the action. The first white tee, legacy cast, landscape-only mode and numeric survey exports retain their own rails. Use [the viewer tests](../../../../tools/test-viewer.mjs) to check the ball position and real camera focus after a backward seek.

## Resume a recording

With `FILM_CACHE` set, [film-cache.mjs](../../../../tools/film-cache.mjs) writes a movie for each continuous group, a `.tail` with the outgoing overlap and a `.json` with checksums. It verifies timestamps and keyframes before accepting a group. A restart with the same command checks the build, edit, recorder, dimensions, sample count, titles and query. It restores the last valid overlap and renders any missing or damaged groups. A changed fingerprint selects another cache directory. Keep `dist/` and use `node tools/film.mjs` with the same arguments and environment to resume an unchanged build directly.

The final join uses stream copy and preserves picture timestamps. Allow room for the previous film, the new sections with their overlaps, the assembled MP4 and roughly 56 MB for the temporary stereo mix. Without `FILM_CACHE`, the recorder streams to one temporary file. Ctrl-C drops the partial staging files. Completed cached groups and the previous film remain available. Keep the final `.mp4.json` next to the MP4. Remove the run's cache only after checking the result.

If a laptop sleeps, check whether the frame counter advances again after waking. A disconnected browser can interrupt an unfinished section. The recorder discards that partial encode. Resume from the same build and look for `Resumed through` in the log to confirm which sections were reused. A frame count printed mid-section indicates progress. The section is saved once its MP4, overlap and checksum file are all present.

## Synchronise the effects

The twelve [prompts and clip names](../../../../sound/prompts.json) describe original effects generated with Sound. Keep the FLAC masters in `sound/`. Nine effects also appear in the interactive mix. The film adds close foliage, grass and a 90-second pass through the morning wildlife. There is no music, commentary, club footage or extracted location audio in this edit.

1. [tour.mjs](../../../../tools/tour.mjs) counts frames. Start each cut at the sum of the preceding frame counts. `IMPACT` and `puttDuration` come from the [ball simulation](../../../../src/engine/ball.js). The edit stores the time until a strike or drop, in seconds relative to the cut. Keep the two parts of the closing putt on a single action clock.
2. [soundtrack.py](../../../../tools/soundtrack.py) converts the edit to 48 kHz sample positions, overlaps adjacent ambience, places local effects in stereo and applies a fixed loudness adjustment with a short look-ahead limiter. Check the rush of air as the ball climbs, the turf at both contacts, and the transitions between the creek, open fairway and evening. For the optional rain inserts, check the sound through the roof and shop glass. Check the club, ball and return echoes at normal speed.
3. [sound.mjs](../../../../tools/sound.mjs) writes chapter bounds, credits and AAC settings. To redo the mix while keeping every encoded picture frame, run `npm run dub -- shots/teven-2k.mp4 shots/remix.mp4`. Use a new destination. The source and its timing list stay together.
4. The live viewer uses [Web Audio](../../../../src/viewer/listen.js) and [the listener model](../../../../src/engine/listener.js). Press **M** or the speaker control after entering the scene. Check the nearest bend from both sides, rotate the camera, seek a passing shower to 42 seconds, walk under the roof and return to orbit. Check that a hidden tab suspends audio and muting releases its buffers. Sound loads on demand.
5. The recorder samples the listener along each camera path and stores the resulting field in the edit list. The offline mix follows the moving water, birds, wind and shelter along the path. The five values for each loop in [loops.json](../../../../sound/loops.json) are the start, end and crossfade in seconds, the high-pass frequency in Hz and the gain in dB. The markers in [repairs.json](../../../../sound/repairs.json) identify ticks in the wind, grove and clearing recordings. Smooth each over 80 ms. Recheck the wet and dry sides of each building after moving the roof. A silent export retains the path for a later dub.

For holes two to six, the morning level follows the listener while `clearing.flac` plays continuously. Both sides of a dissolve read the same sample. A single shot or a jump to a different hole uses the start times in `CLEARING`. If you extend these shots, check the offsets against the length of the recording and listen across the transition into the seventh.

The film and viewer use [the same drive offsets](../../../../sound/drive.json). The main swish at 1.61 seconds in the effects recording falls 51 ms before impact. The sharp strike at 1.955 seconds in that recording lands at `impact`. A stretched, low-pass filtered impact gives both `turf` contacts their softer sound. If the swing or ball flight changes, regenerate the timing list before dubbing.

During `walk`, each listener sample stores the heel contacts since the previous sample in `steps`. The [stride solver](../../../../src/kit/life/stride.js) supplies the phase for each walker. Each contact gives the time from the start of the take, the player and step numbers, the distance in metres and the stereo position. The mixer varies the sound of the tread and lowers the level with distance. Earlier timing lists without these marks use the continuous walking recording.

## Review the result

Use `--drive` for a Teven `drive first` sequence and `--pitch` for `eighth chip`. The [ball check](../../../../tools/check-drive.mjs) projects the ball at the centre of the exposure using the graded terrain, lens and [shutter timing](../../../../tools/tour.mjs). The timing file records the base sample count in `samples`. Older edits default to six. Run the check with the camera and survey version that produced the film.

FFmpeg checks a moving crop on the first tee before impact and on every frame of both flights until the cut. Inspect the contact frame by eye because the shutter can catch the ball in two places. The test compares the inner disc with a ring around the ball. On the first hole the ball should stay brighter than the background. On the eighth the camera can see a shaded ball against bright sky or grass of the same luminance, so the check uses the biggest absolute difference across red, green and blue. It reports the minimum projected diameter and weakest contrast, and flags a difference below 18 levels on an 8-bit scale. Review that time at full size. Motion blur and low-resolution proxies can reduce contrast. A bright object at the predicted position can also pass the test, so inspect both bounces in motion.

With sound enabled, each flight check measures both channels of the decoded AAC track for 100 ms either side of contact. The loudest sample in the standard mix should land within half a frame of the strike. If it misses, check the timing file, the club sound and the audio start time. A different mix with a louder foreground effect may need a separate listening check.

[check-film.mjs](../../../../tools/check-film.mjs) matches the timing list against ffprobe, verifies each frame timestamp, a keyframe at every cut, chapters and colour, decodes the file to the end and checks the stereo track, true peak, silence, black intervals and holds. A hold on the cup is acceptable only after the ball has fallen and before the next cut. Additional static shots need manual review. Watch the encoded movie and listen through the full track as well.

```sh
ffprobe -v error -show_chapters -show_streams shots/teven-2k.mp4
ffmpeg -ss 20.50 -i shots/teven-2k.mp4 -frames:v 1 -q:v 2 shots/impact.jpg
ffmpeg -ss 176.32 -i shots/teven-2k.mp4 -frames:v 1 -q:v 2 shots/drop.jpg
```

Inspect the descent through clouds, fine foliage against bright sky, grass shimmer, reflected banks and cloud changes in motion. Review the grip and shoe contact on both sides of impact. Verify the colour of the encoded H.264 at normal playback size, then at 100% for noise and edge breakup. Report the duration, dimensions, frame rate and any remaining approximations with the file.

For moving shots run `uv run tools/check-motion.py shots/teven-2k.mp4`. The [motion check](../../../../tools/check-motion.py) uses optical flow to line up consecutive frames. It skips planned cuts and incoming dissolves. Each row gives the time and original pixel coordinates of the strongest local change in that section, then the largest fraction of the frame that changed unexpectedly. Watch several frames either side of each event. A branch moving across the lens, a bird or a ripple can all score highly. If an entire tree or shadow appears in one frame, repeat the move with the same time and weather and check the route samples used by `W.prepareFilm`.
