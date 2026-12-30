# WURLD

WURLD makes 3D places, trees and films from code. You write a short script, the engine grows a scene from it, and you look at it in realtime or path trace it for film. It is written in Rust and runs natively and in the browser through WebAssembly.

[![Morning sun through the trees over Teven’s second green and stone bridge](web/src/explore/stills/teven.jpg)](https://wurld-kappa.vercel.app/explore/index.html?world=teven)

*[Explore Teven in Three.js](https://wurld-kappa.vercel.app/explore/index.html?world=teven), [fly all nine holes](https://wurld-kappa.vercel.app/explore/index.html?world=teven&fly) or [visit the course in Rust](https://wurld-kappa.vercel.app/viewer.html?world=teven). Both viewers use the same [landscape recipe and 22 viewpoints](.agents/skills/wurld-place/SKILL.md#survey-sources-and-teven). [Survey sources and credits](legacy/public/credits.html).*

[Render the Teven film locally](docs/ARCHITECTURE.md#a-teven-film-from-the-realtime-renderer) with the Rust WebGPU viewer. Max keeps tree detail and sun shadows stable over each camera move. The edit covers all nine holes with stereo sound and exports a 2560 × 1440 master and a 30-second 1080p cut to `shots/`.

```js
import { asset, params } from "wurld"

const p = params({ age: { default: 60 }, seed: { type: "int", default: 3 } })
export const oak = asset("plant/english-oak", { age: p.age, seed: p.seed }).wind({ speed: "5" })
```

That is the heart of [the oak on the landing page](library/places/landing-oak/place.js). Change the age and it grows again from the first year.

## Try it in a browser

```sh
cd web
npm install
npm run dev        # needs Rust with the wasm32 target and wasm-bindgen 0.2.131
```

| Page | What it is |
| --- | --- |
| [localhost:5173](http://localhost:5173/) | Choose a world or scroll down to grow the interactive oak. |
| [/explore/index.html?world=teven](http://localhost:5173/explore/index.html?world=teven) | The original Three.js scenes for Teven, Fernwater and the Warren View Hotel. |
| [/studio.html](http://localhost:5173/studio.html) | WURLD Studio: a code editor beside a live view |
| [/viewer.html?world=fernwater](http://localhost:5173/viewer.html?world=fernwater) | The viewer: walk, fly along routes, change the hour and the weather. Press `?` for the keys. |

`npm run build` writes the whole site to `web/dist` as static files that work from any folder. [Vercel](vercel.json) deploys it from `main`: `scripts/vercel.sh` installs Rust there and builds the site. The [Pages workflow](.github/workflows/pages.yml) is there for GitHub Pages instead; run it by hand after switching Pages on in the repository settings.

## Use it on your computer

```sh
cargo build --release -p wurld-cli           # target/release/wurld

wurld new place quarry                       # library/places/quarry/place.js to start from
wurld check  library/places/quarry/place.js  # mistakes, with their line
wurld render library/places/quarry/place.js -o quarry.png --size 640x360 --samples 16
wurld make tiny && wurld review tiny         # a whole film in a few seconds, then its report
```

`--device auto` (the default) renders on a graphics card if there is one and on the CPU if not. `--device cpu` gives the reference picture, the same to the bit on every machine. `wurld bench <place>` compares the two. Making films needs `ffmpeg`, and characters that talk also need `flite` and `sox`.

## Three ways to draw the same scene

| Renderer | For | Runs on |
| --- | --- | --- |
| CPU path tracer (`wurld-render`) | The reference picture and final frames, with 3D motion blur | Desktop, and the browser through WebAssembly |
| GPU path tracer (`wurld-gpu`, `pt`) | The same picture, faster on a real graphics card | Desktop, and browsers with WebGPU |
| Realtime renderer (`wurld-gpu`) | Moving around: the studio, the viewer and the landing page | Desktop, WebGPU and WebGL 2 |

## What is in the box

- **Places:** a river valley, a real golf course, a canyon, an alpine lake, a snowy wood and a corner pub in Sydney with its rooms and street.
- **Assets:** 88 parametric plants, rocks, buildings, vehicles and pieces of furniture, each a graph with its own controls.
- **Trees** grown year by year, with wind that travels through a wood and bends them limb by limb.
- **Films** built with `wurld make`, from the brief and story through layout, animation, effects, lighting, render, grade, edit, sound and checks.
- **[Skills](.agents/skills)** that teach an agent each job: story, place, asset, animation, effects, camera, render and review.

![A winding creek through Fernwater in the Three.js viewer](web/src/explore/stills/fernwater.jpg)

*[Fernwater](https://wurld-kappa.vercel.app/explore/index.html?world=fernwater), a valley grown from one seed in Three.js. The [Rust scene](library/places/fernwater/place.json) is available in Studio.*

## Where it is going

The aim is a film, animation and visual effects pipeline that runs itself. [docs/GOALS.md](docs/GOALS.md) sets out the goals, what works today, what does not, and what comes next.

## Find your way round

| Path | What |
| --- | --- |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | How it all works. Read it before changing code. |
| [AGENTS.md](AGENTS.md) | Commands and house rules, for people and agents |
| `crates/` | The engine, one crate per department |
| `library/` | Everything made with it: assets, places and productions |
| `web/` | Landing page, studio and viewer |
| `tools/camera` | Camera paths taken from real footage |
| `legacy/` | The previous Three.js version, kept as a reference |

Library files name their source and licence in `meta`. [Credits](web/public/credits.html) lists the rest.
