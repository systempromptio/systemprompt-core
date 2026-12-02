//! Replicas of one live document opened from one seed, and the exchange of
//! their pending updates.

use systemprompt_drive::collab::LiveReplica;

pub(crate) fn seeded(seed: impl FnOnce(&mut LiveReplica)) -> (LiveReplica, LiveReplica) {
    let mut origin = LiveReplica::open(&[], 7).unwrap();
    seed(&mut origin);
    origin.take_update().unwrap();
    let snapshot = origin.snapshot().unwrap();
    (
        LiveReplica::open(&snapshot, 1).unwrap(),
        LiveReplica::open(&snapshot, 2).unwrap(),
    )
}

pub(crate) fn exchange(a: &mut LiveReplica, b: &mut LiveReplica) {
    let from_a = a.take_update().unwrap();
    let from_b = b.take_update().unwrap();
    if let Some(update) = from_a {
        b.apply_update(&update).unwrap();
    }
    if let Some(update) = from_b {
        a.apply_update(&update).unwrap();
    }
}
