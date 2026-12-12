//! Independent adversarial tests for WE4 search, written against the
//! specification (sections 4 and 7, WD7, WD8, D2, D4) and the crate
//! documentation, using only the public interface. A failing test here names
//! a defect; the report for tracker item T2 classifies each one.

mod common;

#[path = "independent/collapse_probes.rs"]
mod collapse_probes;
#[path = "independent/context_probes.rs"]
mod context_probes;
#[path = "independent/grammar_probes.rs"]
mod grammar_probes;
#[path = "independent/latency_probes.rs"]
mod latency_probes;
#[path = "independent/ranking_probes.rs"]
mod ranking_probes;
#[path = "independent/rework_probes.rs"]
mod rework_probes;
#[path = "independent/unicode_probes.rs"]
mod unicode_probes;
