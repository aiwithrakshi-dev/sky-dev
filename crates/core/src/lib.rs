//! Agent loop, action schema, safety gate and session state.
//!
//! Knows nothing about an operating system or a model vendor: it works through
//! the traits in `sky-platform` and `sky-providers`. Code lands in Phase 3.
