use systemprompt_manifest::services::catalog::PricingOverride;
use systemprompt_manifest::services::{ModelPricing, PriceTier, PriceTierError, PriceTiers};
use systemprompt_wire::canonical::CanonicalUsage;

fn long_context() -> PriceTier {
    PriceTier {
        above_input_tokens: 200_000,
        input_per_million: 6.0,
        output_per_million: 22.5,
        cache_read_per_million: Some(0.6),
        cache_write_per_million: None,
    }
}

fn tiered(tiers: &[PriceTier]) -> ModelPricing {
    ModelPricing {
        input_per_million: 3.0,
        output_per_million: 15.0,
        cache_read_per_million: Some(0.3),
        cache_write_per_million: Some(3.75),
        per_image_cents: None,
        tiers: PriceTiers::new(tiers).expect("valid tiers"),
    }
}

fn used(input: u32, cache_read: u32, cache_creation: u32, output: u32) -> CanonicalUsage {
    CanonicalUsage {
        input_tokens: input,
        output_tokens: output,
        cache_read_tokens: cache_read,
        cache_creation_tokens: cache_creation,
        ..CanonicalUsage::default()
    }
}

#[test]
fn pricing_without_tiers_prices_every_request_at_the_base_rates() {
    let pricing = tiered(&[]);
    assert!(pricing.tiers.is_empty());
    assert_eq!(
        pricing.cost_microdollars(&used(1_000_000, 0, 0, 0)),
        3_000_000
    );
    assert_eq!(
        pricing.cost_microdollars(&used(0, 0, 0, 1_000_000)),
        15_000_000
    );
}

#[test]
fn a_request_below_the_threshold_pays_the_base_rates() {
    let pricing = tiered(&[long_context()]);
    assert_eq!(
        pricing.cost_microdollars(&used(100_000, 50_000, 0, 0)),
        315_000
    );
}

#[test]
fn a_request_at_the_threshold_pays_the_base_rates() {
    let pricing = tiered(&[long_context()]);
    assert_eq!(pricing.cost_microdollars(&used(200_000, 0, 0, 0)), 600_000);
}

#[test]
fn a_request_above_the_threshold_pays_the_tier_on_every_token() {
    let pricing = tiered(&[long_context()]);
    assert_eq!(
        pricing.cost_microdollars(&used(200_001, 0, 0, 0)),
        1_200_006
    );
    assert_eq!(
        pricing.cost_microdollars(&used(100_000, 0, 100_001, 10_000)),
        1_200_004,
        "cache writes count toward the threshold and keep the base cache-write rate the tier \
         does not declare"
    );
    assert_eq!(
        pricing.cost_microdollars(&used(100_000, 100_001, 0, 0)),
        660_001,
        "cache reads count toward the threshold and take the tier's cache-read rate"
    );
}

#[test]
fn the_highest_tier_exceeded_applies() {
    let higher = PriceTier {
        above_input_tokens: 1_000_000,
        input_per_million: 9.0,
        ..long_context()
    };
    let pricing = tiered(&[long_context(), higher]);
    assert_eq!(
        pricing.cost_microdollars(&used(500_000, 0, 0, 0)),
        3_000_000
    );
    assert_eq!(
        pricing.cost_microdollars(&used(2_000_000, 0, 0, 0)),
        18_000_000
    );
}

#[test]
fn a_multiplier_scales_the_tiers_and_an_override_keeps_them() {
    let base = tiered(&[long_context()]);
    let scaled = PricingOverride::resolve(None, Some(2.0), base);
    assert_eq!(scaled.cost_microdollars(&used(200_001, 0, 0, 0)), 2_400_012);

    let over = PricingOverride {
        input_per_million: Some(1.0),
        ..PricingOverride::default()
    };
    let overridden = PricingOverride::resolve(Some(&over), None, base);
    assert_eq!(overridden.cost_microdollars(&used(1_000, 0, 0, 0)), 1_000);
    assert_eq!(
        overridden.cost_microdollars(&used(200_001, 0, 0, 0)),
        1_200_006
    );
}

#[test]
fn thresholds_must_strictly_increase() {
    let same = PriceTiers::new(&[long_context(), long_context()]);
    assert!(matches!(same, Err(PriceTierError::NotIncreasing { .. })));
    let lower = PriceTier {
        above_input_tokens: 100_000,
        ..long_context()
    };
    let decreasing = PriceTiers::new(&[long_context(), lower]);
    assert!(matches!(
        decreasing,
        Err(PriceTierError::NotIncreasing {
            previous: 200_000,
            threshold: 100_000
        })
    ));
}

#[test]
fn a_negative_rate_is_refused() {
    let negative = PriceTier {
        cache_write_per_million: Some(-1.0),
        ..long_context()
    };
    assert!(matches!(
        PriceTiers::new(&[negative]),
        Err(PriceTierError::NegativeRate { threshold: 200_000 })
    ));
}

#[test]
fn tiers_parse_from_yaml_and_invalid_tiers_fail_to_load() {
    let pricing: ModelPricing = serde_yaml::from_str(
        "input_per_million: 3.0\noutput_per_million: 15.0\ncache_read_per_million: 0.3\n\
         tiers:\n  - above_input_tokens: 200000\n    input_per_million: 6.0\n    \
         output_per_million: 22.5\n",
    )
    .expect("parses");
    assert_eq!(pricing.tiers.declared().count(), 1);

    let untiered: ModelPricing =
        serde_yaml::from_str("input_per_million: 3.0\noutput_per_million: 15.0\n").expect("parses");
    assert!(untiered.tiers.is_empty());
    let written = serde_yaml::to_string(&untiered).expect("serialises");
    assert!(!written.contains("tiers"), "{written}");

    let decreasing: Result<ModelPricing, _> = serde_yaml::from_str(
        "input_per_million: 3.0\noutput_per_million: 15.0\ntiers:\n  - above_input_tokens: \
         200000\n    input_per_million: 6.0\n    output_per_million: 22.5\n  - \
         above_input_tokens: 100000\n    input_per_million: 9.0\n    output_per_million: 30.0\n",
    );
    assert!(decreasing.is_err());

    let negative: Result<ModelPricing, _> = serde_yaml::from_str(
        "input_per_million: 3.0\noutput_per_million: 15.0\ntiers:\n  - above_input_tokens: \
         200000\n    input_per_million: -6.0\n    output_per_million: 22.5\n",
    );
    assert!(negative.is_err());
}
