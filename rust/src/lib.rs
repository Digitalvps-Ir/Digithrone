#[cfg(windows)]
pub mod advanced;
#[cfg(windows)]
pub mod capture;
mod datagram;
#[cfg(windows)]
pub mod device;
pub mod dns;
pub mod egress;
pub mod experience;
#[cfg(any(test, windows))]
mod fragments;
pub mod import;
pub mod layout;
#[cfg(windows)]
pub mod library;
pub mod policy;
pub mod profile_edit;
#[cfg(any(test, windows))]
pub mod proxy;
pub mod pulse;
#[cfg(windows)]
pub mod routes;
pub mod routing;
pub mod split;
pub mod store;
mod stream;
pub mod transport;
pub mod tun;
mod tunnel;
#[cfg(windows)]
pub mod uplink;
mod upstream;
#[cfg(windows)]
pub mod windows;
pub mod wireguard;
