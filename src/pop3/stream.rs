//! The stream under a POP3 session (`docs/mail.md`, 「A POP3 account」). The POP3 client reads on past the end of
//! a connection without ever yielding, and waits for a silent server without limit; both are ended here as read
//! errors, after which the stream stays failed so no later command waits again or reads a late answer as its own.

use std::future::Future;
use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::time::{Sleep, sleep};

use crate::adapters::servers::MailStream;

/// How long a POP3 server may send nothing while it is waited for, however long its whole answer takes.
pub const SILENCE: Duration = Duration::from_secs(60);

/// A connection to a POP3 server whose end and whose silence are read errors.
#[derive(Debug)]
pub struct Bounded {
  inner: Box<dyn MailStream>,
  silence: Option<Pin<Box<Sleep>>>,
  failed: Option<io::ErrorKind>,
}

impl Bounded {
  pub fn new(inner: Box<dyn MailStream>) -> Self {
    Self {
      inner,
      silence: None,
      failed: None,
    }
  }

  fn standing(&self) -> io::Result<()> {
    self.failed.map_or(Ok(()), |kind| Err(kind.into()))
  }

  fn fail(&mut self, why: io::Error) -> Poll<io::Result<()>> {
    self.failed = Some(why.kind());
    self.silence = None;

    Poll::Ready(Err(why))
  }
}

impl AsyncRead for Bounded {
  fn poll_read(
    mut self: Pin<&mut Self>,
    cx: &mut Context<'_>,
    buf: &mut ReadBuf<'_>,
  ) -> Poll<io::Result<()>> {
    self.standing()?;

    let (filled, room) = (buf.filled().len(), buf.remaining());

    match Pin::new(&mut self.inner).poll_read(cx, buf) {
      Poll::Ready(Ok(())) if room > 0 && buf.filled().len() == filled => {
        self.fail(io::Error::new(io::ErrorKind::UnexpectedEof, "the server closed the connection"))
      }
      Poll::Ready(Ok(())) => {
        self.silence = None;
        Poll::Ready(Ok(()))
      }
      Poll::Ready(Err(why)) => self.fail(why),
      Poll::Pending => {
        let silence = self.silence.get_or_insert_with(|| Box::pin(sleep(SILENCE)));

        match silence.as_mut().poll(cx) {
          Poll::Ready(()) => {
            self.fail(io::Error::new(io::ErrorKind::TimedOut, "the server sent nothing in time"))
          }
          Poll::Pending => Poll::Pending,
        }
      }
    }
  }
}

impl AsyncWrite for Bounded {
  fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, bytes: &[u8]) -> Poll<io::Result<usize>> {
    self.standing()?;

    Pin::new(&mut self.inner).poll_write(cx, bytes)
  }

  fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
    self.standing()?;

    Pin::new(&mut self.inner).poll_flush(cx)
  }

  fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
    Pin::new(&mut self.inner).poll_shutdown(cx)
  }
}
