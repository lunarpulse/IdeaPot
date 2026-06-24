// Planted Guard B violation: this `web` crate depends on `ideapot-adapters`,
// making an adapter reachable from the wasm32 build. Guard B must flag it.

pub use ideapot_adapters;
