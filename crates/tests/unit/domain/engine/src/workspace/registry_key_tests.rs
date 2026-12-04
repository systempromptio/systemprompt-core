//! The writer registry keys a root by its device and inode alone, so one
//! directory reached by two paths is one slot: here the held root is renamed
//! while its slot is held, and taking it under its new name collides.

use systemprompt_engine::workspace::isolation::{RegistryError, WriterRegistry};

#[test]
fn one_directory_under_two_paths_is_one_slot() {
    let dir = tempfile::tempdir().unwrap();
    let base = systemprompt_engine::environment::host::settle(dir.path());
    let registry = WriterRegistry::at(&base.join("registry")).unwrap();
    let first = base.join("first");
    let second = base.join("second");
    std::fs::create_dir(&first).unwrap();
    let slot = registry.take(&first, false).unwrap();
    std::fs::rename(&first, &second).unwrap();

    let again = registry.take(&second, false);

    assert!(slot.is(&second));
    assert!(
        matches!(&again, Err(RegistryError::Held { root }) if *root == second),
        "{again:?}"
    );
}
