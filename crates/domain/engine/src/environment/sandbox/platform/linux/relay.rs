//! The launcher's half of a destination: accept on the listening socket the
//! child created inside its namespace, connect to the real destination from
//! outside it, and copy both ways until either side closes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io;
use std::net::TcpListener as StdListener;
use std::os::fd::OwnedFd;

use systemprompt_traits::OwnedTask;
use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::Handle;
use tokio::task::JoinSet;

pub(super) fn start(
    runtime: &Handle,
    listener: OwnedFd,
    host: String,
    port: u16,
) -> io::Result<OwnedTask<()>> {
    let listener = StdListener::from(listener);
    listener.set_nonblocking(true)?;
    let _entered = runtime.enter();
    let listener = TcpListener::from_std(listener)?;
    Ok(OwnedTask::spawn(
        "sandbox-relay",
        serve(listener, host, port),
    ))
}

async fn serve(listener: TcpListener, host: String, port: u16) {
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok((inbound, _)) => {
                    connections.spawn(carry(inbound, host.clone(), port));
                },
                Err(error) => {
                    tracing::debug!(%host, port, error = %error, "sandbox relay stopped accepting");
                    break;
                },
            },
            Some(_) = connections.join_next(), if !connections.is_empty() => {},
        }
    }
}

async fn carry(mut inbound: TcpStream, host: String, port: u16) {
    match TcpStream::connect((host.as_str(), port)).await {
        Ok(mut outbound) => {
            if let Err(error) = tokio::io::copy_bidirectional(&mut inbound, &mut outbound).await {
                tracing::trace!(%host, port, error = %error, "sandbox relay connection ended");
            }
        },
        Err(error) => {
            tracing::debug!(%host, port, error = %error, "sandbox relay could not reach its destination");
        },
    }
}
