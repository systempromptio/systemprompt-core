use axum::http::{HeaderMap, HeaderName, HeaderValue, Uri};
use systemprompt_security::extraction::{CARRIER_HEADERS, carried_credentials};

const TOKEN: &str = "eyJhbGciOiJFZERTQSJ9.eyJzdWIiOiJ1In0.c2ln";

fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
    let mut headers = HeaderMap::new();
    for (name, value) in pairs {
        headers.append(
            HeaderName::from_bytes(name.as_bytes()).expect("header name"),
            HeaderValue::from_str(value).expect("header value"),
        );
    }
    headers
}

fn carried(pairs: &[(&str, &str)], uri: &str) -> Vec<String> {
    carried_credentials(&headers(pairs), &uri.parse::<Uri>().expect("uri"))
}

#[test]
fn a_request_without_a_credential_carries_none() {
    assert!(carried(&[], "/").is_empty());
    assert!(carried(&[("authorization", "Bearer "), ("cookie", "a=b")], "/?x=y").is_empty());
}

#[test]
fn every_value_of_every_carrier_header_is_read_once() {
    for name in CARRIER_HEADERS {
        assert_eq!(
            carried(
                &[(name, "Bearer one"), (name, "bearer two"), (name, "one")],
                "/"
            ),
            ["one", "two"],
            "{name}"
        );
    }
}

#[test]
fn a_cookie_and_a_query_value_are_read_when_they_are_signed_tokens() {
    let cookies = format!("theme=dark; access_token={TOKEN}; sp=sp-live-abc.def");
    assert_eq!(carried(&[("cookie", cookies.as_str())], "/"), [TOKEN]);
    let quoted = format!("other=\"{TOKEN}\"");
    assert_eq!(
        carried(&[("cookie", "a=b"), ("cookie", quoted.as_str())], "/"),
        [TOKEN]
    );
    assert_eq!(
        carried(&[], &format!("/x?a=1&access_token={TOKEN}")),
        [TOKEN]
    );
    let encoded = TOKEN.replace('.', "%2E");
    assert_eq!(carried(&[], &format!("/x?access_token={encoded}")), [TOKEN]);
    assert!(carried(&[], "/x?access_token=sp-live-abc.def").is_empty());
}
