//! RFC 8484 POST over authenticated HTTP/2 or HTTP/1.1. No redirects, ambient
//! proxy, cookies, compression, external resolver or plaintext retries.
use super::{
    AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, Mode, Result, SocketAddr, addr, bad, io,
};
const INVALID: &str = "نمونهٔ DNS امن را به شکل https://dns.example@192.0.2.1/dns-query وارد کنید";
pub(super) fn parse(text: &str) -> Result<(SocketAddr, Mode)> {
    let (endpoint, path) = text.split_once('/').unwrap_or((text, "dns-query"));
    if path.len() > 512
        || path.starts_with('/')
        || !path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.~/".contains(&b))
        || path.split('/').any(|s| matches!(s, "." | ".."))
    {
        return Err(INVALID);
    }
    let (name, ip) = endpoint
        .split_once('@')
        .map(|(n, ip)| (Some(n), ip))
        .unwrap_or((None, endpoint));
    let address = addr(ip, 443).map_err(|_| INVALID)?;
    let server = match name {
        Some(n) if n == n.trim() && n.parse::<std::net::IpAddr>().is_err() => {
            crate::profile_edit::valid_host(n).map_err(|_| INVALID)?
        }
        Some(_) => return Err(INVALID),
        None => address.ip().to_string(),
    };
    Ok((address, Mode::Https(server, format!("/{path}"))))
}
async fn chunks<R: AsyncRead + Unpin>(s: &mut R) -> io::Result<Vec<u8>> {
    let mut out = vec![];
    for _ in 0..=128 {
        let mut line = vec![];
        while line.len() < 10 {
            let byte = s.read_u8().await?;
            if byte == b'\r' {
                break;
            }
            if !byte.is_ascii_hexdigit() {
                return Err(bad());
            }
            line.push(byte);
        }
        if line.len() >= 10 || s.read_u8().await? != b'\n' {
            return Err(bad());
        }
        let n = usize::from_str_radix(std::str::from_utf8(&line).map_err(|_| bad())?, 16)
            .map_err(|_| bad())?;
        let pos = out.len();
        if n > 65535 - pos {
            return Err(bad());
        }
        out.resize(pos + n, 0);
        s.read_exact(&mut out[pos..]).await?;
        if s.read_u16().await? != 0x0d0a {
            return Err(bad());
        }
        if n == 0 && pos >= 12 {
            return Ok(out);
        }
        if n == 0 {
            return Err(bad());
        }
    }
    Err(bad())
}
pub(super) async fn post_h2<S: AsyncRead + AsyncWrite + Unpin>(
    s: S,
    host: &str,
    port: u16,
    path: &str,
    q: &[u8],
) -> io::Result<Vec<u8>> {
    use http::header::{ACCEPT, CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_TYPE};
    let authority = if port == 443 {
        host.to_owned()
    } else {
        format!("{host}:{port}")
    };
    let request = http::Request::post(format!("https://{authority}{path}"))
        .version(http::Version::HTTP_2)
        .header(ACCEPT, "application/dns-message")
        .header(CONTENT_TYPE, "application/dns-message")
        .header(CONTENT_LENGTH, q.len())
        .body(())
        .map_err(|_| bad())?;
    let (client, connection) = h2::client::Builder::new()
        .enable_push(false)
        .max_header_list_size(8192)
        .max_concurrent_streams(1)
        .max_send_buffer_size(65536)
        .handshake::<_, bytes::Bytes>(s)
        .await
        .map_err(|_| bad())?;
    let exchange = async {
        let mut client = client.ready().await.map_err(|_| bad())?;
        let (response, mut sender) = client.send_request(request, false).map_err(|_| bad())?;
        sender
            .send_data(bytes::Bytes::copy_from_slice(q), true)
            .map_err(|_| bad())?;
        let response = response.await.map_err(|_| bad())?;
        let headers = response.headers();
        if response.status() != http::StatusCode::OK
            || headers.contains_key(CONTENT_ENCODING)
            || headers.get_all(CONTENT_TYPE).iter().count() != 1
            || !headers[CONTENT_TYPE]
                .as_bytes()
                .eq_ignore_ascii_case(b"application/dns-message")
            || headers.get_all(CONTENT_LENGTH).iter().count() > 1
        {
            return Err(bad());
        }
        let length = headers
            .get(CONTENT_LENGTH)
            .map(|v| {
                v.to_str()
                    .map_err(|_| bad())?
                    .parse::<u16>()
                    .map_err(|_| bad())
            })
            .transpose()?;
        let mut body = response.into_body();
        let mut msg = vec![];
        while let Some(data) = body.data().await {
            let part = data.map_err(|_| bad())?;
            if part.len() > 65535 - msg.len() {
                return Err(bad());
            }
            msg.extend_from_slice(&part);
            body.flow_control()
                .release_capacity(part.len())
                .map_err(|_| bad())?;
        }
        if msg.len() < 12 || length.is_some_and(|n| n as usize != msg.len()) {
            return Err(bad());
        }
        Ok(msg)
    };
    // Drive the session only until this lookup finishes. Cancellation drops
    // both futures and cannot leave a detached connection on an old uplink.
    tokio::pin!(exchange);
    tokio::select! { result=&mut exchange=>result, done=connection=>{done.map_err(|_|bad())?;exchange.await} }
}
pub(super) async fn post<S: AsyncRead + AsyncWrite + Unpin>(
    mut s: S,
    host: &str,
    port: u16,
    path: &str,
    q: &[u8],
) -> io::Result<Vec<u8>> {
    let authority = if port == 443 {
        host.to_owned()
    } else {
        format!("{host}:{port}")
    };
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: {authority}\r\nAccept: application/dns-message\r\nContent-Type: application/dns-message\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        q.len()
    );
    s.write_all(req.as_bytes()).await?;
    s.write_all(q).await?;
    s.flush().await?;
    let head = crate::upstream::read_header(&mut s).await?;
    let mut headers = [httparse::EMPTY_HEADER; 64];
    let mut res = httparse::Response::new(&mut headers);
    if !res.parse(&head).map_err(|_| bad())?.is_complete() || res.code != Some(200) {
        return Err(bad());
    }
    let (mut typ, mut chunked, mut length) = (false, false, None);
    for h in res.headers.iter() {
        match h.name.to_ascii_lowercase().as_str() {
            "content-type" if !typ && h.value.eq_ignore_ascii_case(b"application/dns-message") => {
                typ = true
            }
            "transfer-encoding" if !chunked && h.value.eq_ignore_ascii_case(b"chunked") => {
                chunked = true
            }
            "content-length" if length.is_none() && h.value.iter().all(u8::is_ascii_digit) => {
                length = Some(
                    std::str::from_utf8(h.value)
                        .map_err(|_| bad())?
                        .parse::<u16>()
                        .map_err(|_| bad())?,
                );
            }
            "content-type" | "transfer-encoding" | "content-length" | "content-encoding" => {
                return Err(bad());
            }
            _ => (),
        }
    }
    if !typ || chunked == length.is_some() {
        return Err(bad());
    }
    if chunked {
        return chunks(&mut s).await;
    }
    let n = length.filter(|n| *n >= 12).ok_or_else(bad)?;
    let mut msg = vec![0; n as usize];
    s.read_exact(&mut msg).await?;
    Ok(msg)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn h2_framing_multi_chunk_and_rejections() {
        for case in 0..5 {
            let (client, server) = tokio::io::duplex(8192);
            let serve = async {
                let mut conn = h2::server::handshake(server).await.unwrap();
                let (req, mut respond) = conn.accept().await.unwrap().unwrap();
                assert_eq!(req.uri().to_string(), "https://dns.invalid:8443/dns-query");
                assert_eq!(req.method(), http::Method::POST);
                let mut body = req.into_body();
                let sender = async {
                    assert_eq!(&body.data().await.unwrap().unwrap()[..], b"abc");
                    let mut r = http::Response::builder()
                        .status(if case == 1 { 302 } else { 200 })
                        .header(
                            "Content-Type",
                            if case == 2 {
                                "text/html"
                            } else {
                                "application/dns-message"
                            },
                        );
                    if case == 3 {
                        r = r.header("Content-Encoding", "gzip");
                    }
                    let mut stream = respond.send_response(r.body(()).unwrap(), false).unwrap();
                    stream
                        .send_data(bytes::Bytes::from_static(b"abcdef"), false)
                        .unwrap();
                    stream
                        .send_data(
                            bytes::Bytes::from_static(if case == 4 { b"ghi" } else { b"ghijkl" }),
                            true,
                        )
                        .unwrap();
                };
                let driver = async { while conn.accept().await.is_some() {} };
                tokio::join!(sender, driver);
            };
            let run = post_h2(client, "dns.invalid", 8443, "/dns-query", b"abc");
            let (_, reply) = tokio::time::timeout(std::time::Duration::from_secs(3), async {
                tokio::join!(serve, run)
            })
            .await
            .unwrap();
            if case == 0 {
                assert_eq!(reply.unwrap(), b"abcdefghijkl");
            } else {
                assert!(reply.is_err());
            }
        }
    }
    #[tokio::test]
    async fn post_bounds_status_content_type_and_no_redirects() {
        for (fields, body, ok) in [
            ("Content-Length: 12", "abcdefghijkl", true),
            (
                "Transfer-Encoding: chunked",
                "4\r\nabcd\r\n8\r\nefghijkl\r\n0\r\n\r\n",
                true,
            ),
            (
                "Transfer-Encoding: chunked\r\nContent-Length: 12",
                "abcdefghijkl",
                false,
            ),
            ("Content-Length: 65536", "", false),
            (
                "Content-Length: 12\r\nContent-Type: text/html",
                "abcdefghijkl",
                false,
            ),
            ("Transfer-Encoding: chunked", "fffeeeee\r\n", false),
            ("Content-Length: 12", "short", false),
            (
                "Content-Length: 12\r\nContent-Length: 12",
                "abcdefghijkl",
                false,
            ),
            ("Location: https://example.invalid", "", false),
        ] {
            let (mut a, b) = tokio::io::duplex(2048);
            let task = tokio::spawn(async move {
                let h = crate::upstream::read_header(&mut a).await.unwrap();
                assert!(h.starts_with(b"POST /dns-query HTTP/1.1\r\nHost: dns.invalid:8443\r\n"));
                let mut buf = [0; 3];
                a.read_exact(&mut buf).await.unwrap();
                assert_eq!(&buf, b"abc");
                let status = if fields.starts_with("Location") {
                    "302 Found"
                } else {
                    "200 OK"
                };
                a.write_all(format!("HTTP/1.1 {status}\r\nContent-Type: application/dns-message\r\n{fields}\r\n\r\n{body}").as_bytes()).await.unwrap();
            });
            let r = post(b, "dns.invalid", 8443, "/dns-query", b"abc").await;
            task.await.unwrap();
            if ok {
                assert_eq!(r.unwrap(), b"abcdefghijkl");
            } else {
                assert!(r.is_err());
            }
        }
    }
}
