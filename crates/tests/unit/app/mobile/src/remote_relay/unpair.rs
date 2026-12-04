//! An unpair with the person's token revokes the phone's relay device; one
//! without it only forgets the kept desktop.

use std::sync::Arc;
use std::time::Duration;

use systemprompt_mobile::{
    DesktopVault, MemoryDesktopVault, PersonToken, RelayDesktopLink, RemoteControl,
    read_desktop_pairing,
};
use systemprompt_remote::keys::KeyPair;
use systemprompt_remote::pairing::{Pairing, PairingRequest};

use super::desktop::{ScriptedDesktop, ScriptedRelay, now_ms, protocol};

#[derive(Debug)]
struct Person(Option<&'static str>);

impl PersonToken for Person {
    fn bearer(&self) -> Option<String> {
        self.0.map(str::to_owned)
    }
}

fn control(
    person: Option<&'static str>,
) -> (
    Arc<ScriptedDesktop>,
    Arc<MemoryDesktopVault>,
    Arc<RemoteControl>,
) {
    let key = KeyPair::generate().expect("a key");
    let pairing = Pairing::create(PairingRequest {
        instance: "https://demo.example".to_owned(),
        desktop_key: key.public,
        now: now_ms(),
        ttl_ms: 60_000,
        relay: Some(format!("sprp1_{}", "A".repeat(43))),
    })
    .expect("a pairing");
    let desktop = ScriptedDesktop::new(key, pairing);
    let vault = Arc::new(MemoryDesktopVault::default());
    let link = RelayDesktopLink::new(
        Arc::new(ScriptedRelay(Arc::clone(&desktop))),
        vault.clone(),
        protocol(),
    )
    .with_handshake_timeout(Duration::from_secs(5))
    .with_person(Arc::new(Person(person)));
    (desktop, vault, RemoteControl::new(Arc::new(link), false))
}

async fn pair_and_unpair(desktop: &ScriptedDesktop, remote: &RemoteControl) {
    let code = desktop.pairing.encode(&protocol());
    let pairing = read_desktop_pairing(&code, &protocol(), i64::try_from(now_ms()).expect("fits"))
        .expect("reads");
    remote
        .pair(pairing, "Pixel".to_owned())
        .await
        .expect("pairs");
    remote.unpair().await.expect("unpairs");
}

#[tokio::test]
async fn unpair_with_the_person_token_revokes_the_claimed_device() {
    let (desktop, vault, remote) = control(Some("person-jwt"));
    pair_and_unpair(&desktop, &remote).await;
    let revoked = desktop.with(|desk| desk.revoked.clone());
    assert_eq!(
        revoked,
        vec![(
            "https://demo.example".to_owned(),
            "device-1".to_owned(),
            "person-jwt".to_owned()
        )]
    );
    assert!(vault.open().expect("opens").is_none());
}

#[tokio::test]
async fn unpair_without_a_person_token_only_forgets() {
    let (desktop, vault, remote) = control(None);
    pair_and_unpair(&desktop, &remote).await;
    assert!(desktop.with(|desk| desk.revoked.is_empty()));
    assert!(vault.open().expect("opens").is_none());
}
