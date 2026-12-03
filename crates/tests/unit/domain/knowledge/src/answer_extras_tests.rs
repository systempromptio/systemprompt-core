//! The rerank port, the confidence verdict and the synopsis context.

use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use systemprompt_identifiers::{KnowledgeChunkId, KnowledgeDocumentId, KnowledgeSpaceId};
use systemprompt_knowledge::answer::confidence::{MatchConfidence, WEAK_MATCH_THRESHOLD, verdict};
use systemprompt_knowledge::answer::rerank::{
    FusionReason, RerankBreaker, RerankFailure, Reranker, ScoreSource, UnavailableReranker,
    cooldown, rerank_hits,
};
use systemprompt_knowledge::answer::synopsis::{
    ChunkContext, ContextStrategy, clean_synopsis, is_code_chunk, prefix, synopsis_prompt,
};
use systemprompt_knowledge::search::service::Hit;
use systemprompt_knowledge::search::snippet::Snippet;
use systemprompt_knowledge::search::store::Passage;

fn hit(content: &str, score: f64) -> Hit {
    Hit {
        passage: Passage {
            chunk: KnowledgeChunkId::generate(),
            document: KnowledgeDocumentId::generate(),
            space: KnowledgeSpaceId::generate(),
            title: "t".to_owned(),
            heading_path: String::new(),
            lang: "en".to_owned(),
            sequence: 0,
            content: content.to_owned(),
        },
        score,
        snippet: Snippet {
            text: String::new(),
            highlights: Vec::new(),
            cut_before: false,
            cut_after: false,
        },
    }
}

#[derive(Debug)]
struct Reverse;

#[async_trait]
impl Reranker for Reverse {
    fn provider(&self) -> &'static str {
        "test"
    }

    fn endpoint(&self) -> &'static str {
        "local"
    }

    async fn rerank(&self, _q: &str, docs: &[String]) -> Result<Vec<(usize, f64)>, RerankFailure> {
        Ok((0..docs.len()).rev().map(|i| (i, 0.9)).collect())
    }
}

#[derive(Debug)]
struct Down;

#[async_trait]
impl Reranker for Down {
    fn provider(&self) -> &'static str {
        "down"
    }

    fn endpoint(&self) -> &'static str {
        "local"
    }

    async fn rerank(&self, _q: &str, _d: &[String]) -> Result<Vec<(usize, f64)>, RerankFailure> {
        Err(RerankFailure::Status(503))
    }
}

#[tokio::test]
async fn the_unavailable_reranker_keeps_the_fused_order() {
    let breaker = RerankBreaker::default();
    let hits = vec![hit("a", 0.1), hit("b", 0.05)];
    let (out, trace) = rerank_hits(Some(&UnavailableReranker), &breaker, "q", hits).await;
    assert_eq!(out[0].passage.content, "a");
    assert_eq!(trace.scoring, ScoreSource::Fusion);
    assert_eq!(trace.reason, Some(FusionReason::NoProvider));
}

#[tokio::test]
async fn a_reranker_reorders_and_scores() {
    let breaker = RerankBreaker::default();
    let hits = vec![hit("a", 0.1), hit("b", 0.05)];
    let reranker: Arc<dyn Reranker> = Arc::new(Reverse);
    let (out, trace) = rerank_hits(Some(reranker.as_ref()), &breaker, "q", hits).await;
    assert_eq!(out[0].passage.content, "b");
    assert!((out[0].score - 0.9).abs() < f64::EPSILON);
    assert_eq!(trace.scoring, ScoreSource::CrossEncoder);
}

#[tokio::test]
async fn a_failure_on_the_wire_opens_the_breaker() {
    let breaker = RerankBreaker::default();
    let (_, trace) = rerank_hits(Some(&Down), &breaker, "q", vec![hit("a", 0.1)]).await;
    assert_eq!(trace.reason, Some(FusionReason::Error));
    let (_, trace) = rerank_hits(Some(&Down), &breaker, "q", vec![hit("a", 0.1)]).await;
    assert_eq!(trace.reason, Some(FusionReason::BreakerOpen));
    assert!(!breaker.remaining("down", "local", Instant::now()).is_zero());
}

#[test]
fn the_cooldown_doubles_up_to_fifteen_minutes() {
    assert_eq!(cooldown(1), Duration::from_mins(1));
    assert_eq!(cooldown(2), Duration::from_mins(2));
    assert_eq!(cooldown(20), Duration::from_mins(15));
    assert!(!RerankFailure::Status(400).opens_breaker());
    assert!(RerankFailure::Status(429).opens_breaker());
}

#[test]
fn the_verdict_is_unrated_without_a_cross_encoder() {
    let fused = verdict(Some(0.02), ScoreSource::Fusion, WEAK_MATCH_THRESHOLD);
    assert_eq!(fused.confidence, MatchConfidence::Unrated);
    let low = verdict(Some(0.5), ScoreSource::CrossEncoder, WEAK_MATCH_THRESHOLD);
    assert_eq!(low.confidence, MatchConfidence::Low);
    let high = verdict(Some(0.8), ScoreSource::CrossEncoder, WEAK_MATCH_THRESHOLD);
    assert_eq!(high.confidence, MatchConfidence::High);
    assert!(high.confidence_note.is_none());
}

#[test]
fn the_prefix_follows_the_strategy() {
    let chunk = ChunkContext {
        content: "plain prose",
        heading_path: "Intro > Setup",
        synopsis: Some("About setup."),
    };
    assert_eq!(
        prefix(ContextStrategy::Auto, "Doc", &chunk),
        "Doc\nIntro > Setup"
    );
    assert_eq!(
        prefix(ContextStrategy::Llm, "Doc", &chunk),
        "Doc\nAbout setup."
    );
    assert_eq!(prefix(ContextStrategy::Off, "Doc", &chunk), "");
    let bare = ChunkContext {
        heading_path: "",
        ..chunk
    };
    assert_eq!(
        prefix(ContextStrategy::Auto, "Doc", &bare),
        "Doc\nAbout setup."
    );
    assert!(ContextStrategy::Auto.needs_synopsis("", true));
    assert!(!ContextStrategy::Auto.needs_synopsis("H", true));
}

#[test]
fn code_chunks_get_no_prefix_and_synopses_are_cleaned() {
    let code = "x\n```\nfn main() { println!(\"long code body here\"); }\n```\n";
    assert!(is_code_chunk(code));
    assert_eq!(
        clean_synopsis("  \"One   short line.\"  "),
        "One short line."
    );
    let asked = synopsis_prompt("nl", "body", "excerpt");
    assert!(asked.system.contains("Dutch (nl)"));
    assert!(asked.user.contains("<excerpt>\nexcerpt\n</excerpt>"));
}
