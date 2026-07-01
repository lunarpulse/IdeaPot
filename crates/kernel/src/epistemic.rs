// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epistemic tier — the four trust levels from D8.
//!
//! A substrate primitive: domain uses it for the epistemic-status FSM,
//! the render port uses it for the badge contract. Lives in kernel so
//! both layers import from one canonical source (D8, D33).

/// Epistemic tier — the four trust levels from D8.
///
/// A substrate primitive: domain uses it for the epistemic-status FSM,
/// the render port uses it for the badge contract. Lives in kernel so
/// both layers import from one canonical source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EpistemicTier {
    HumanVerified,
    ActivelyApproved,
    LazyPassed,
    MachineAsserted,
}

impl EpistemicTier {
    /// Canonical kebab-case string for HTML `data-epistemic-tier` attributes
    /// and CSS modifier classes. This is the single canonical mapping —
    /// every consumer uses this method, no one hand-writes the string.
    pub fn css_class(&self) -> &'static str {
        match self {
            Self::HumanVerified => "human-verified",
            Self::ActivelyApproved => "actively-approved",
            Self::LazyPassed => "lazy-passed",
            Self::MachineAsserted => "machine-asserted",
        }
    }
}

impl std::fmt::Display for EpistemicTier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.css_class())
    }
}
