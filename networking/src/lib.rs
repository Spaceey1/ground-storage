use std::{error::Error, fmt::Display, ops::Deref};

mod upnp;

// Structs that implement this will initialize themselves
// once, then should never change so they are thread safe.
// If you need to make a new connection on a new port etc.
// the struct should be reinitialized
/// Trait representing a port open to WAN. This is done with upnp but more implementations/fallbacks
/// may come in the future.
pub trait ConnectionGuard: Send + Sync {
    fn get_port(&self) -> u16;
    fn get_addr(&self) -> String;
}

#[derive(Debug)]
pub enum ConnectionError {
    Other(Box<dyn Error>),
}

impl Display for ConnectionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Other(e) => write!(f, "Some other error {e}"),
        }
    }
}

impl Error for ConnectionError {}

pub fn get_connection(preffered_port: u16) -> Result<Box<dyn ConnectionGuard>, ConnectionError> {
    Ok(Box::new(
        upnp::add_port(preffered_port).map_err(|e| ConnectionError::Other(Box::new(e)))?,
    ))
}

impl ConnectionGuard for Box<dyn ConnectionGuard> {
    fn get_port(&self) -> u16 {
        self.deref().get_port()
    }
    fn get_addr(&self) -> String {
        self.deref().get_addr()
    }
}
