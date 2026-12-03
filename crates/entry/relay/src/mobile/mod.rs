//! The phone's sign-in through the instance.
//!
//! The phone signs in the way the desktop does, through the system browser
//! and the instance's own login, and leaves with a revocable device
//! credential and a short device-bound token issued by the deployment's
//! token authority.
//!
//! 1. The app opens `GET /mobile/authorize?redirect_uri&code_challenge&state&
//!    device_name` in the system browser. A signed-out browser goes through the
//!    instance login and back; a signed-in one sees a consent page.
//! 2. Allow answers `303` to the app's callback with a single-use code that
//!    lives ten minutes and is bound to the PKCE challenge.
//! 3. `POST /mobile/token` trades the code, its S256 verifier and the phone's
//!    peer id for a `sprm1_` credential and a one-hour token. The credential is
//!    a phone row of the relay, so it is listed with, and revoked like, paired
//!    phones, and it opens the device socket.
//! 4. `POST /mobile/refresh` issues a fresh token from the credential, `GET
//!    /mobile/session` tells a token's account and device, and `POST
//!    /mobile/revoke` signs the phone out.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod authorize;
pub mod branding;
pub mod browser;
pub mod copy;
pub mod jwt;
pub mod page;
pub mod params;
pub mod session;
pub mod token;

pub const REDIRECT_URI: &str = "systemprompt://relay/callback";
pub const LOGIN_PATH: &str = "/admin/login";
pub const CODE_TTL: chrono::Duration = chrono::Duration::minutes(10);
pub const OPEN_GRANTS_PER_USER: u32 = 10;
