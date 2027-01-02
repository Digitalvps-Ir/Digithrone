//! Explicit carrier check. Each sample has its own ID and a fresh UDP association.
use digithrone::transport::Listener;
use std::{
    net::SocketAddr,
    time::{Duration, Instant},
};
pub const TARGET: SocketAddr = SocketAddr::V4(std::net::SocketAddrV4::new(
    std::net::Ipv4Addr::new(1, 1, 1, 1),
    53,
));
pub const COUNT: usize = 3;
pub async fn measure(listener: &Listener, target: SocketAddr) -> Vec<u128> {
    let mut samples = Vec::new();
    for _ in 0..COUNT {
        let mut q = query();
        if getrandom::fill(&mut q[..2]).is_err() {
            break;
        }
        let start = Instant::now();
        if let Ok(Ok(b)) = tokio::time::timeout(
            Duration::from_secs(4),
            listener.check_udp(target, q.clone()),
        )
        .await
            && valid(&b, &q)
        {
            samples.push(start.elapsed().as_millis());
        }
    }
    samples
}

pub fn query() -> Vec<u8> {
    b"\x00\x00\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x07example\x03com\x00\x00\x01\x00\x01"
        .to_vec()
}
pub fn valid(b: &[u8], q: &[u8]) -> bool {
    q.len() >= 12
        && b.len() > q.len()
        && b[..2] == q[..2]
        && b[2] & 0x82 == 0x80
        && b[3] & 15 == 0
        && b[4..6] == [0, 1]
        && b[6..8] != [0, 0]
        && b[12..q.len()] == q[12..]
}
