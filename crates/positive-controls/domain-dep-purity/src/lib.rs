// Planted purity violation: this `domain` crate depends on `rand`. The domain
// dep-graph purity guard (cargo tree name-match) must flag it.

pub use rand;
