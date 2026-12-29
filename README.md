# WURLD

Build 3D worlds, animation and effects procedurally. A scene is a graph of nodes in a JSON file; cooking it produces geometry, materials, lights and cameras for a renderer. The foundation is Rust, and it runs natively and in the browser as WebAssembly.

```sh
cargo run -p wurld-cli -- cook library/places/pebble-flat/place.json
cargo run -p wurld-cli -- nodes
cargo test --workspace
```

- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) is the contract: the data model, the file formats, how to add a node, an asset, a place or a story, and who owns which crate.
- `crates/` holds the workspace. `wurld-core` and `wurld-graph` are finished; the node library has its first nodes; the renderers and exporters are signatures waiting to be filled in.
- `library/` holds assets (`assets/<category>/<name>.json`) and places (`places/<id>/place.json`).
- `legacy/` holds the previous Three.js renderer, kept for reference.
