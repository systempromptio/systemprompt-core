//! The one cost function.
//!
//! Every billable path — the gateway and the internal agent path alike —
//! prices a request by calling [`ModelPricing::cost_microdollars`] with a
//! [`CanonicalUsage`]. Taking the usage type directly is what makes a second
//! arithmetic impossible: the four billable counts arrive already disjoint
//! (`input_tokens` excludes cache reads, `reasoning_tokens` is inside
//! `output_tokens`), so no caller can transpose two same-typed arguments or
//! quietly price a subset of them. The rates come from the highest price tier
//! the request's total input (uncached input, cache reads and cache writes)
//! exceeds, else from the base rates, and apply to the whole request.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::model::ModelPricing;
use systemprompt_wire::canonical::CanonicalUsage;

struct Rates {
    input: f64,
    output: f64,
    cache_read: f64,
    cache_write: f64,
}

impl ModelPricing {
    #[must_use]
    pub fn cost_microdollars(&self, usage: &CanonicalUsage) -> i64 {
        let rates = self.rates_for(usage);
        let rate = |count: u32, per_million: f64| (f64::from(count) / 1_000_000.0) * per_million;
        let total = rate(usage.input_tokens, rates.input)
            + rate(usage.output_tokens, rates.output)
            + rate(usage.cache_read_tokens, rates.cache_read)
            + rate(usage.cache_creation_tokens, rates.cache_write);
        (total * 1_000_000.0).round() as i64
    }

    fn rates_for(&self, usage: &CanonicalUsage) -> Rates {
        let total_input = u64::from(usage.input_tokens)
            + u64::from(usage.cache_read_tokens)
            + u64::from(usage.cache_creation_tokens);
        self.tiers.for_input(total_input).map_or_else(
            || Rates {
                input: self.input_per_million,
                output: self.output_per_million,
                cache_read: self.cache_read_rate(),
                cache_write: self.cache_write_rate(),
            },
            |tier| Rates {
                input: tier.input_per_million,
                output: tier.output_per_million,
                cache_read: tier
                    .cache_read_per_million
                    .unwrap_or_else(|| self.cache_read_rate()),
                cache_write: tier
                    .cache_write_per_million
                    .unwrap_or_else(|| self.cache_write_rate()),
            },
        )
    }
}
