//! Adapt binary frames to a VMess stream without an extra task or an unbounded queue.
use super::{Pipe, invalid};
use futures_util::{Sink, Stream};
use std::{
    io,
    pin::Pin,
    task::{Context, Poll, ready},
};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{Bytes, Message},
};

pub(super) struct Binary {
    socket: WebSocketStream<Pipe>,
    pending: Bytes,
    pong: bool,
    eof: bool,
}
impl Binary {
    pub fn new(socket: WebSocketStream<Pipe>) -> Self {
        Self {
            socket,
            pending: Bytes::new(),
            pong: false,
            eof: false,
        }
    }
}
impl AsyncRead for Binary {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if buf.remaining() == 0 || self.eof {
            return Poll::Ready(Ok(()));
        }
        loop {
            if self.pong {
                ready!(Pin::new(&mut self.socket).poll_flush(cx)).map_err(|_| invalid())?;
                self.pong = false;
            }
            if !self.pending.is_empty() {
                let n = buf.remaining().min(self.pending.len());
                buf.put_slice(&self.pending.split_to(n));
                return Poll::Ready(Ok(()));
            }
            match ready!(Pin::new(&mut self.socket).poll_next(cx)) {
                Some(Ok(Message::Binary(data))) => self.pending = data,
                Some(Ok(Message::Ping(_))) => self.pong = true,
                Some(Ok(Message::Pong(_))) => (),
                None | Some(Ok(Message::Close(_))) => {
                    self.eof = true;
                    return Poll::Ready(Ok(()));
                }
                _ => return Poll::Ready(Err(invalid())),
            }
        }
    }
}
impl AsyncWrite for Binary {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        if buf.is_empty() {
            return Poll::Ready(Ok(0));
        }
        let mut ws = Pin::new(&mut self.socket);
        ready!(ws.as_mut().poll_ready(cx)).map_err(|_| invalid())?;
        let n = buf.len().min(16384);
        ws.start_send(Message::Binary(Bytes::copy_from_slice(&buf[..n])))
            .map_err(|_| invalid())?;
        Poll::Ready(Ok(n))
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.socket)
            .poll_flush(cx)
            .map_err(|_| invalid())
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.socket)
            .poll_close(cx)
            .map_err(|_| invalid())
    }
}
