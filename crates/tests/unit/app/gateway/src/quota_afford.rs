use chrono::Utc;
use systemprompt_gateway::quota::{
    MIN_OUTPUT_TOKENS, QuotaDetail, QuotaDimension, QuotaEstimate, afforded, estimate,
};
use systemprompt_manifest::services::ModelPricing;

fn pricing() -> ModelPricing {
    ModelPricing {
        input_per_million: 2.0,
        output_per_million: 10.0,
        ..ModelPricing::default()
    }
}

fn breach(dimension: QuotaDimension, limit: i64, used: i64) -> QuotaDetail {
    QuotaDetail {
        window_seconds: 2_100,
        subject: "api_key".to_owned(),
        dimension: Some(dimension),
        limit: Some(limit),
        used: Some(used),
        resets_at: Utc::now(),
        retry_after_seconds: 1,
    }
}

fn whole_ceiling() -> QuotaEstimate {
    estimate(40_000, 128_000, None, &pricing())
}

#[test]
fn a_cost_breach_is_cleared_by_the_largest_output_the_window_affords() {
    let asked = whole_ceiling();
    assert_eq!(asked.cost_microdollars, 1_300_000);
    let lowered = afforded(
        asked,
        &breach(QuotaDimension::CostMicrodollars, 200_000, 1_300_000),
        &pricing(),
        MIN_OUTPUT_TOKENS,
    )
    .expect("a 0.20 USD window affords 18000 output tokens after the input");
    assert_eq!(lowered.input_tokens, asked.input_tokens);
    assert_eq!(lowered.output_tokens, 18_000);
    assert_eq!(lowered.cost_microdollars, 200_000);
}

#[test]
fn spend_already_in_the_window_lowers_what_is_afforded() {
    let lowered = afforded(
        whole_ceiling(),
        &breach(QuotaDimension::CostMicrodollars, 200_000, 1_400_000),
        &pricing(),
        MIN_OUTPUT_TOKENS,
    )
    .expect("0.10 USD of room is left");
    assert_eq!(lowered.output_tokens, 8_000);
}

#[test]
fn a_window_without_room_for_the_floor_still_refuses() {
    let none = afforded(
        whole_ceiling(),
        &breach(QuotaDimension::CostMicrodollars, 200_000, 1_480_000),
        &pricing(),
        MIN_OUTPUT_TOKENS,
    );
    assert_eq!(none, None, "0.02 USD buys the input and nothing visible");
    let under_thinking = afforded(
        whole_ceiling(),
        &breach(QuotaDimension::CostMicrodollars, 200_000, 1_300_000),
        &pricing(),
        MIN_OUTPUT_TOKENS + 32_000,
    );
    assert_eq!(
        under_thinking, None,
        "the floor carries the thinking budget"
    );
}

#[test]
fn an_output_token_breach_gives_back_exactly_the_excess() {
    let lowered = afforded(
        whole_ceiling(),
        &breach(QuotaDimension::OutputTokens, 50_000, 150_000),
        &pricing(),
        MIN_OUTPUT_TOKENS,
    )
    .expect("28000 output tokens are left");
    assert_eq!(lowered.output_tokens, 28_000);
}

#[test]
fn request_and_input_breaches_are_not_relieved_by_output() {
    for dimension in [QuotaDimension::Requests, QuotaDimension::InputTokens] {
        assert_eq!(
            afforded(
                whole_ceiling(),
                &breach(dimension, 10, 11),
                &pricing(),
                MIN_OUTPUT_TOKENS,
            ),
            None
        );
    }
}
