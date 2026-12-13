//! One request, one reply: what the CLI (and later the interfaces) use to talk to the server.

use crate::protocol::{ClientMessage, ServerMessage, read_message, write_message};
use crate::transport;
use std::io::{self, BufReader};

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("{}", tr!("Mirador n'est pas lancé ({0}).", .0))]
    NotRunning(String),
    #[error("{}", tr!("Échange interrompu avec Mirador : {0}", .0))]
    Io(#[from] io::Error),
    #[error("{}", tr!("Mirador a fermé la connexion sans répondre."))]
    NoReply,
}

pub fn request(address: &str, message: &ClientMessage) -> Result<ServerMessage, ClientError> {
    let stream =
        transport::connect(address).map_err(|_| ClientError::NotRunning(address.into()))?;
    write_message(&stream, message)?;
    read_message(BufReader::new(&stream))?.ok_or(ClientError::NoReply)
}

/// True when a Mirador answers on `address`.
pub fn is_running(address: &str) -> bool {
    matches!(
        request(address, &ClientMessage::Ping),
        Ok(ServerMessage::Pong { .. })
    )
}
