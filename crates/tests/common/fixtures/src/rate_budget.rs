//! Bounded admissions against a per-second budget that keeps refilling while
//! a test runs.
//!
//! The kernel's per-client throttles are GCRA buckets: a refused request costs
//! nothing and a token returns every `1s / per_second`. A test that spends a
//! budget and then expects the very next request to be refused races that
//! refill. [`drain`] sends until the first refusal and counts what was
//! admitted, and [`assert_drew_spent_budget`] judges the count against the
//! burst a bucket of its own would hold and against the most a spent bucket
//! can have refilled in the measured time, so a separate bucket always fails
//! and elapsed time never fails a shared one.

use std::future::Future;
use std::time::Instant;

pub struct Drained {
    pub admitted: u64,
    pub refused_at: Option<Instant>,
}

pub async fn drain<F, Fut>(limit: u64, mut refused: F) -> anyhow::Result<Drained>
where
    F: FnMut(u64) -> Fut,
    Fut: Future<Output = anyhow::Result<bool>>,
{
    for attempt in 0..limit {
        let sent = Instant::now();
        if refused(attempt).await? {
            return Ok(Drained {
                admitted: attempt,
                refused_at: Some(sent),
            });
        }
    }
    Ok(Drained {
        admitted: limit,
        refused_at: None,
    })
}

pub fn refill_bound(since: Instant, per_second: u64) -> anyhow::Result<u64> {
    let elapsed_ms = u64::try_from(since.elapsed().as_millis())?;
    Ok(elapsed_ms.saturating_mul(per_second) / 1000 + 1)
}

pub fn assert_drew_spent_budget(
    drained: &Drained,
    burst: u64,
    per_second: u64,
    since: Instant,
    what: &str,
) -> anyhow::Result<Instant> {
    let refilled = refill_bound(since, per_second)?;
    let admitted = drained.admitted;
    assert!(
        admitted < burst,
        "{what} draws on the spent budget: it admitted a whole burst of {burst}"
    );
    assert!(
        admitted <= refilled,
        "{what} draws on the spent budget: it admitted {admitted}, more than the {refilled} \
         the bucket can have refilled since it was spent"
    );
    drained
        .refused_at
        .ok_or_else(|| anyhow::anyhow!("{what} was never refused"))
}
