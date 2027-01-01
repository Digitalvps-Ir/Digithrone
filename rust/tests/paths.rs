use digithrone::{
    policy::{Binding, Plan},
    routing::Router,
    tun::{Apps, Underlay},
};
use std::{
    future::Future,
    io,
    net::SocketAddr,
    pin::Pin,
    sync::{Arc, Mutex},
};
use tokio::net::TcpStream;
struct Spy {
    owner: Option<&'static str>,
    calls: Mutex<Vec<Option<String>>>,
}
impl Underlay for Spy {
    fn owner(&self, _: SocketAddr, _: SocketAddr) -> Option<String> {
        self.owner.map(String::from)
    }
    fn direct<'a>(
        &'a self,
        _: SocketAddr,
        interface: Option<&'a str>,
    ) -> Pin<Box<dyn Future<Output = io::Result<TcpStream>> + Send + 'a>> {
        self.calls.lock().unwrap().push(interface.map(String::from));
        Box::pin(async { Err(io::ErrorKind::ConnectionAborted.into()) })
    }
}
#[tokio::test]
async fn block_precedes_split_and_direct_never_becomes_an_unbound_proxy() {
    let doc = serde_json::json!({"rules":[{"action":"reject","ip_cidr":["198.51.100.0/24"]},{"action":"route","outbound":-2,"ip_cidr":["10.0.0.0/8"]}],"final":-1});
    let router = Router::load(&doc, std::path::Path::new(".")).unwrap();
    let local = "192.0.2.1:50000".parse().unwrap();
    let proxy = "127.0.0.1:0".parse().unwrap();
    for (owner, dst, expected) in [
        (Some("game.exe"), "198.51.100.8:443", None),
        (None, "10.0.0.1:443", None),
        (
            Some("game.exe"),
            "203.0.113.8:443",
            Some(Some("LAN".to_string())),
        ),
        (
            Some("game.exe"),
            "10.0.0.1:443",
            Some(Some("LAN".to_string())),
        ),
        (Some("voice.exe"), "10.0.0.1:443", Some(None)),
        (Some("media.exe"), "203.0.113.8:443", Some(None)),
    ] {
        let spy = Arc::new(Spy {
            owner,
            calls: Mutex::new(vec![]),
        });
        let apps = Apps {
            driver: spy.clone(),
            policy: Plan {
                bindings: vec![Binding {
                    executable: "game.exe".into(),
                    interface: "LAN".into(),
                    fallback: false,
                }],
                vpn: None,
                mode: "exclude".into(),
                selected: vec!["media.exe".into()],
            },
        };
        let result = apps
            .dial(proxy, local, dst.parse().unwrap(), Some(&router))
            .await
            .unwrap_err();
        assert_eq!(
            result.kind(),
            if expected.is_some() {
                io::ErrorKind::ConnectionAborted
            } else {
                io::ErrorKind::PermissionDenied
            }
        );
        assert_eq!(
            *spy.calls.lock().unwrap(),
            expected.into_iter().collect::<Vec<_>>()
        );
    }
}
