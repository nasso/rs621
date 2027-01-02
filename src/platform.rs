#[cfg(target_family = "wasm")]
mod wasm;

#[cfg(target_family = "wasm")]
pub use self::wasm::{Send, Sync};

#[cfg(not(target_family = "wasm"))]
mod native;

#[cfg(not(target_family = "wasm"))]
pub use self::native::{Send, Sync};

pub trait SendFuture: std::future::Future + Send {}

impl<T> SendFuture for T where T: std::future::Future + Send {}
