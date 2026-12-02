# systemprompt-routines

Scheduled routines: the routine and run types every routines backend speaks,
the local clock that decides when a routine runs, the local store of routines
and runs with its sync protocol, and the credentials a routine may name.

The crate has no server dependencies, so a client links all of it.

```rust
use systemprompt_routines::clock::next_run;
use systemprompt_routines::model::RoutineDefinition;

fn upcoming(definition: &RoutineDefinition, now_ms: i64) -> Option<i64> {
    next_run(definition, now_ms)
}
```
