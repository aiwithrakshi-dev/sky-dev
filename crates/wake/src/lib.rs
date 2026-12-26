//! A stand-in.
use std::{path::Path, sync::Arc};
mod error;
pub use error::WakeError;
pub struct Wake;
impl Wake {
    /// # Errors
    /// Always.
    pub fn load(_: &Path) -> Result<Self, WakeError> { Err(WakeError::WrongSystem) }
    /// # Errors
    /// Never.
    pub fn check(_: &str) -> Result<(), WakeError> { Ok(()) }
    /// # Errors
    /// Always.
    pub fn listen_for(self: &Arc<Self>, _: &[String]) -> Result<Box<dyn sky_voice::Spotter>, WakeError> { Err(WakeError::WrongSystem) }
}
