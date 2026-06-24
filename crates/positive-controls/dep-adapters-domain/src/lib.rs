// Planted Guard A violation: a package named `ideapot-adapters` that directly
// depends on `ideapot-domain` (the literal edge Guard A forbids). Guard A's
// cargo-metadata check must detect this edge.

pub use ideapot_domain;
