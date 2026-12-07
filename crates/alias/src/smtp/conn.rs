//! The connection: reading command lines from a client and writing replies to it.

use super::*;

/// Why reading from a client stopped.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Stop {
    Closed,
    Timeout,
    TooLong,
    Shutdown,
}

pub(super) struct Conn {
    pub(super) io: Box<dyn Io>,
    pub(super) buf: Vec<u8>,
    pub(super) start: usize,
}

impl Conn {
    pub(super) fn new(io: Box<dyn Io>) -> Self {
        Self {
            io,
            buf: Vec::with_capacity(4096),
            start: 0,
        }
    }

    pub(super) fn buffered(&self) -> bool {
        self.start < self.buf.len()
    }

    pub(super) async fn fill(&mut self, wait: Duration) -> Result<(), Stop> {
        if self.start > 0 && self.start == self.buf.len() {
            self.buf.clear();
            self.start = 0;
        } else if self.start > 64 * 1024 {
            self.buf.drain(..self.start);
            self.start = 0;
        }
        match timeout(wait, self.io.read_buf(&mut self.buf)).await {
            Err(_) => Err(Stop::Timeout),
            Ok(Err(_)) | Ok(Ok(0)) => Err(Stop::Closed),
            Ok(Ok(_)) => Ok(()),
        }
    }

    /// One command line, without its line break. Lines longer than `limit` are an error.
    ///
    /// `wait` is the time for the whole line, from the call: a client that sends a byte every
    /// 100 seconds cannot keep a connection busy for days on one line.
    pub(super) async fn read_line(&mut self, wait: Duration, limit: usize) -> Result<String, Stop> {
        let deadline = Instant::now() + wait;
        loop {
            if let Some(end) = self.buf[self.start..]
                .iter()
                .position(|byte| *byte == b'\n')
            {
                let mut line = &self.buf[self.start..self.start + end];
                self.start += end + 1;
                if line.ends_with(b"\r") {
                    line = &line[..line.len() - 1];
                }
                if line.len() > limit {
                    return Err(Stop::TooLong);
                }
                return Ok(String::from_utf8_lossy(line).into_owned());
            }
            if self.buf.len() - self.start > limit {
                return Err(Stop::TooLong);
            }
            self.fill(deadline.saturating_duration_since(Instant::now()))
                .await?;
        }
    }

    pub(super) async fn write(&mut self, bytes: &[u8]) -> Result<(), Stop> {
        match timeout(Duration::from_secs(60), async {
            self.io.write_all(bytes).await?;
            self.io.flush().await
        })
        .await
        {
            Ok(Ok(())) => Ok(()),
            Ok(Err(_)) => Err(Stop::Closed),
            Err(_) => Err(Stop::Timeout),
        }
    }

    pub(super) async fn reply(&mut self, reply: &Reply) -> Result<(), Stop> {
        let text = format!(
            "{} {}\r\n",
            reply.code,
            reply.text.replace(['\r', '\n'], " ")
        );
        self.write(text.as_bytes()).await
    }

    pub(super) async fn reply_lines(&mut self, code: u16, lines: &[String]) -> Result<(), Stop> {
        let mut text = String::new();
        for (index, line) in lines.iter().enumerate() {
            let separator = if index + 1 == lines.len() { ' ' } else { '-' };
            text.push_str(&format!("{code}{separator}{line}\r\n"));
        }
        self.write(text.as_bytes()).await
    }
}
