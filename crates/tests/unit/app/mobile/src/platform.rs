//! The two operating-system inputs every phone hands the core: the APNs
//! device token as the instance takes it, and what a pairing-code scan holds.

use systemprompt_mobile::{PairingScan, apns_device_token, read_pairing_scan};

const CODE: &str = "0a1b2c3d4e5f60718293a4b5c6d7e8f9";

#[test]
fn an_apns_token_is_lowercase_hexadecimal_two_digits_a_byte() {
    assert_eq!(
        apns_device_token(vec![0x00, 0x0a, 0xff, 0x10, 0xab]),
        "000aff10ab"
    );
    let token: Vec<u8> = (0..32).collect();
    let text = apns_device_token(token);
    assert_eq!(text.len(), 64);
    assert!(
        text.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );
}

#[test]
fn an_empty_apns_token_is_empty_text_for_the_inbox_to_refuse() {
    assert_eq!(apns_device_token(Vec::new()), "");
}

#[test]
fn a_bare_code_is_read_trimmed_with_no_instance() {
    assert_eq!(
        read_pairing_scan(&format!("  {CODE}\n")),
        Some(PairingScan {
            code: CODE.to_owned(),
            instance: None,
        })
    );
}

#[test]
fn an_address_carrying_a_code_names_the_instance_origin() {
    assert_eq!(
        read_pairing_scan(&format!("https://demo.systemprompt.io/pair?code={CODE}")),
        Some(PairingScan {
            code: CODE.to_owned(),
            instance: Some("https://demo.systemprompt.io".to_owned()),
        })
    );
    assert_eq!(
        read_pairing_scan(&format!("http://localhost:8765/?x=1&code={CODE}")),
        Some(PairingScan {
            code: CODE.to_owned(),
            instance: Some("http://localhost:8765".to_owned()),
        })
    );
}

#[test]
fn what_holds_no_pairing_code_is_none() {
    for scanned in [
        "",
        "   ",
        "short",
        "two words here",
        "https://demo.systemprompt.io/",
        "https://demo.systemprompt.io/pair?code=",
        "https://demo.systemprompt.io/pair?code=has%20space",
        "mailto:someone@example.com",
        "ftp://demo.systemprompt.io/?code=0a1b2c3d4e5f6071",
    ] {
        assert_eq!(read_pairing_scan(scanned), None, "{scanned:?}");
    }
    let long = "a".repeat(257);
    assert_eq!(read_pairing_scan(&long), None);
}

#[test]
fn an_address_naming_two_codes_is_refused() {
    assert_eq!(
        read_pairing_scan(&format!(
            "https://demo.systemprompt.io/?code={CODE}&code={CODE}"
        )),
        None
    );
}
