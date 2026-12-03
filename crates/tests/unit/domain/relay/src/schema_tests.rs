use systemprompt_relay::schema::RELAY_SCHEMAS;

#[test]
fn the_member_declares_its_three_tables_with_their_required_columns() {
    let tables: Vec<&str> = RELAY_SCHEMAS.iter().map(|(table, _, _)| *table).collect();
    assert_eq!(
        tables,
        ["relay_devices", "relay_pairings", "relay_mobile_grants"]
    );
    for (table, sql, columns) in RELAY_SCHEMAS {
        assert!(sql.contains(&format!("CREATE TABLE IF NOT EXISTS {table}")));
        for column in *columns {
            assert!(sql.contains(column), "{table} declares {column}");
        }
    }
}

#[test]
fn the_relay_stores_peer_ids_and_hashes_never_keys_or_secrets() {
    for (_, sql, _) in RELAY_SCHEMAS {
        assert!(!sql.contains("public_key"));
        assert!(!sql.contains("credential TEXT"));
    }
    let (_, devices, _) = RELAY_SCHEMAS[0];
    assert!(devices.contains("credential_hash"));
    assert!(devices.contains("REFERENCES users(id)"));
}
