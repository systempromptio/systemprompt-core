//! The output ceiling a breached quota window still affords.
//!
//! Admission reserves a request's whole `max_tokens`, so a client that asks
//! for the model's ceiling on every call is refused by any cost window smaller
//! than that worst case, however little the window has spent. When the breach
//! is of the cost or the output-token ceiling, [`afforded`] finds the largest
//! output the window still has room for. The caller reserves that instead and
//! sends the request upstream with `max_tokens` lowered to it, so the request
//! cannot cost more than was admitted. A request the window cannot give the
//! floor to is refused as before.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_manifest::services::ModelPricing;
use systemprompt_wire::canonical::CanonicalUsage;

use super::decision::{QuotaDetail, QuotaDimension};
use super::estimate::QuotaEstimate;

/// The least visible output a lowered request is sent with.
pub const MIN_OUTPUT_TOKENS: u32 = 1_024;

/// The estimate with its output lowered far enough to clear `breach`.
///
/// `None` when the breach is not of a ceiling output can relieve (requests,
/// input tokens, an unevaluated window) or when what is left is under
/// `floor_tokens`.
#[must_use]
pub fn afforded(
    estimate: QuotaEstimate,
    breach: &QuotaDetail,
    pricing: &ModelPricing,
    floor_tokens: u32,
) -> Option<QuotaEstimate> {
    let over = breach
        .used?
        .checked_sub(breach.limit?)
        .filter(|over| *over > 0)?;
    let highest = estimate
        .output_tokens
        .checked_sub(1)
        .filter(|highest| *highest >= floor_tokens)?;
    let output_tokens = match breach.dimension? {
        QuotaDimension::OutputTokens => i64::from(estimate.output_tokens)
            .checked_sub(over)
            .and_then(|tokens| u32::try_from(tokens).ok())
            .filter(|tokens| *tokens >= floor_tokens)?,
        QuotaDimension::CostMicrodollars => largest_output_within(
            estimate.input_tokens,
            pricing,
            estimate.cost_microdollars.checked_sub(over)?,
            (floor_tokens, highest),
        )?,
        QuotaDimension::Requests | QuotaDimension::InputTokens => return None,
    };
    Some(QuotaEstimate {
        input_tokens: estimate.input_tokens,
        output_tokens,
        cost_microdollars: cost(estimate.input_tokens, output_tokens, pricing),
    })
}

fn cost(input_tokens: u32, output_tokens: u32, pricing: &ModelPricing) -> i64 {
    pricing.cost_microdollars(&CanonicalUsage {
        input_tokens,
        output_tokens,
        ..CanonicalUsage::default()
    })
}

// Why: the cost function rounds, so the largest affordable output is searched
// with that same function instead of being derived by dividing the budget.
fn largest_output_within(
    input_tokens: u32,
    pricing: &ModelPricing,
    budget_microdollars: i64,
    (floor, highest): (u32, u32),
) -> Option<u32> {
    if cost(input_tokens, floor, pricing) > budget_microdollars {
        return None;
    }
    let (mut low, mut high) = (floor, highest);
    while low < high {
        let mid = low + (high - low).div_ceil(2);
        if cost(input_tokens, mid, pricing) <= budget_microdollars {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    Some(low)
}
