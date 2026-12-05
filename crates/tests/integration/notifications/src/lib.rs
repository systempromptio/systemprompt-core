//! Database-backed tests of the notifications pipeline and service. Each test
//! owns a disposable database, so it alone produces and drains the
//! `notifications` outbox consumer's facts.

#[cfg(test)]
mod audience;
#[cfg(test)]
mod coalescing;
#[cfg(test)]
mod consumer;
#[cfg(test)]
mod delivery;
#[cfg(test)]
mod delivery_lease;
#[cfg(test)]
mod delivery_retries;
#[cfg(test)]
mod digest;
#[cfg(test)]
mod escalation;
#[cfg(test)]
mod fact_decoding;
#[cfg(test)]
mod fact_retries;
#[cfg(test)]
mod harness;
#[cfg(test)]
mod mentions;
#[cfg(test)]
mod own_rules;
#[cfg(test)]
mod ownership;
#[cfg(test)]
mod plane;
#[cfg(test)]
mod policy;
#[cfg(test)]
mod proposal_notices;
#[cfg(test)]
mod receipts;
#[cfg(test)]
mod retention;
#[cfg(test)]
mod revocation;
#[cfg(test)]
mod self_mentions;
#[cfg(test)]
mod simulate;
#[cfg(test)]
mod streams;
#[cfg(test)]
mod visibility;
