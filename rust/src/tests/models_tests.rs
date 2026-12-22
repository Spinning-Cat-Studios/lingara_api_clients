use std::num::NonZeroU8;

use crate::models::{DialogueNpc, DialogueTurnRequest, Pedagogy, VocabRequest};

/// 18.12.26r AC1: a generated object struct has `builder()`, and a required
/// field left unset fails `try_into()` with a `ConversionError` that names it.
#[test]
fn builder_reports_missing_required_field() {
    // lingara: literal — AC1 leaves target_lang unset on purpose
    let built: Result<VocabRequest, _> = VocabRequest::builder().level(2).source_lang("en").try_into();
    let error: crate::models::error::ConversionError = built.unwrap_err();
    assert_eq!(error.to_string(), "no value supplied for target_lang");
}

/// 18.12.26r AC2: built with only its required fields, a model serialises
/// exactly as the literal that spells every optional field empty and the
/// spec-defaulted `pedagogy` at its spec default. `DialogueTurnRequest`
/// carries every kind: an optional `Option`, `Vec` and map, and a spec default.
#[test]
fn builder_and_literal_serialise_alike() {
    let npc = || DialogueNpc::builder().name("Auntie Lin");
    let level = NonZeroU8::new(3).unwrap();
    let built: DialogueTurnRequest = DialogueTurnRequest::builder()
        .npc(npc())
        .source_lang("en")
        .target_lang("zh")
        .level(level)
        .line("饺子多少钱？")
        .try_into()
        .unwrap();
    // lingara: literal — the comparison side of AC2 spells every field
    let literal = DialogueTurnRequest {
        checkpoint: None,
        edges: Vec::new(),
        facts: Default::default(),
        history: Vec::new(),
        level,
        line: "饺子多少钱？".parse().unwrap(),
        npc: npc().try_into().unwrap(),
        pedagogy: Pedagogy::Subtle,
        scene: None,
        source_lang: "en".into(),
        target_lang: "zh".into(),
    };
    assert_eq!(serde_json::to_value(&built).unwrap(), serde_json::to_value(&literal).unwrap());
}
