//! A scripted transport for tests: each expected request maps to a canned
//! reply, taken from the protocol docs or from captures.

use std::sync::{Arc, Mutex};

use crate::{Transport, TransportError};

#[derive(Default)]
pub struct FakeTransport {
    script: Vec<(Vec<u8>, Option<Vec<u8>>)>,
    /// Every payload the driver sent, in order. Shared so a test can read it
    /// after handing the transport over.
    pub sent: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl FakeTransport {
    pub fn new() -> Self {
        Self::default()
    }

    /// When a request starts with `request`, answer with `reply` (`None` =
    /// time out). Later entries for the same request win, so a test can
    /// override a default.
    pub fn on(mut self, request: &[u8], reply: Option<&[u8]>) -> Self {
        self.script.push((request.to_vec(), reply.map(<[u8]>::to_vec)));
        self
    }
}

impl Transport for FakeTransport {
    fn request(
        &mut self,
        payload: &[u8],
        is_reply: &dyn Fn(&[u8]) -> bool,
    ) -> Result<Option<Vec<u8>>, TransportError> {
        self.sent.lock().unwrap().push(payload.to_vec());
        let reply = self
            .script
            .iter()
            .rev()
            .find(|(req, _)| payload.starts_with(req))
            .ok_or_else(|| TransportError(format!("unscripted request {payload:02x?}")))?
            .1
            .clone();
        Ok(reply.filter(|r| is_reply(r)))
    }
}
