//! The API's types, generated from the spec (ADR 29.9.26p D2): every
//! request and response body, and the event enum each stream yields.
//!
//! Timestamps and ids are the server's strings, never `chrono` or `uuid`
//! types. An integer the spec bounds below by 1 is a `NonZero*` type, so
//! `VocabRequest.count` is `Option<NonZeroU8>`.
//!
//! Build a request with `T::builder()…try_into()?` (ADR 18.12.26r): an unset
//! optional field takes its default, so the construction survives an additive
//! /v1 version that a struct literal would not. These builders live in
//! `models::builder`; the client's is the crate-root `ClientBuilder`. A
//! required field left unset is a `models::error::ConversionError`.

pub use crate::generated::models::*;
pub use crate::generated::streams::{
    CreateLessonPlanEvent, GenerateVocabularyEvent, SendDialogueTurnEvent, SendTutorMessageEvent, StreamEventsEvent, StreamLessonPlanEvent,
};

#[cfg(test)]
#[path = "tests/models_tests.rs"]
mod tests;
