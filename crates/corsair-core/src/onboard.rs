//! Reading onboard profiles from a Bragi mouse (docs/protocol/bragi.md).
//!
//! Read-only: opens a resource, asks its size, reads it and closes it. It
//! never changes the device's mode and never writes a resource.

use std::collections::BTreeMap;

use corsair_proto::bragi::{self, ProfileResource, Status};

use crate::{SharedTransport, TransportError};

/// Same short-lived handle as the key map uses.
const HANDLE: u8 = 0x01;
/// Larger than any profile resource we expect; guards against a bad size.
const MAX_SIZE: usize = 4096;

/// Every resource read, by ID. A failure is kept as text so one refused
/// resource doesn't hide the rest.
pub type Dump = BTreeMap<u16, Result<Vec<u8>, String>>;

fn exchange(t: &SharedTransport, payload: &[u8], what: &str) -> Result<Vec<u8>, TransportError> {
    let cmd = payload[1];
    let reply = t
        .lock()
        .map_err(|_| TransportError("transport lock poisoned".into()))?
        .request(payload, &|p| p.get(1) == Some(&cmd))?
        .ok_or_else(|| TransportError(format!("{what}: no reply")))?;
    let r = bragi::parse_reply(&reply).ok_or_else(|| TransportError(format!("{what}: short reply")))?;
    match r.status {
        Status::Ok => Ok(r.value.to_vec()),
        s => Err(TransportError(format!("{what}: device answered {s:?}"))),
    }
}

/// Read one resource. The handle is closed even when reading fails.
pub fn read_resource(t: &SharedTransport, target: u8, res: ProfileResource) -> Result<Vec<u8>, TransportError> {
    exchange(t, &bragi::open_profile_request(target, HANDLE, res), "open")?;
    let data = read_open(t, target);
    let closed = exchange(t, &bragi::close_handle_request(target, HANDLE), "close");
    let data = data?;
    closed.map(|_| data)
}

fn read_open(t: &SharedTransport, target: u8) -> Result<Vec<u8>, TransportError> {
    let probe = exchange(t, &bragi::probe_handle_request(target, HANDLE), "probe")?;
    let size = bragi::probed_size(&probe).ok_or_else(|| TransportError("probe: short reply".into()))? as usize;
    if size > MAX_SIZE {
        return Err(TransportError(format!("implausible size {size}")));
    }
    let mut out = Vec::with_capacity(size);
    while out.len() < size {
        let chunk = exchange(t, &bragi::read_handle_request(target, HANDLE), "read")?;
        if chunk.is_empty() {
            return Err(TransportError("read: empty chunk".into()));
        }
        out.extend_from_slice(&chunk[..chunk.len().min(size - out.len())]);
    }
    Ok(out)
}

/// Read the profile list and everything reachable from it. The bindings
/// format is unknown, so links are found by looking for 16-bit values in the
/// profile file range (0x6D60 and up) at any offset. A false hit only costs a
/// refused open.
pub fn dump(t: &SharedTransport, target: u8) -> Dump {
    let mut seen = Dump::new();
    let mut queue = vec![ProfileResource::LIST];
    while let Some(res) = queue.pop() {
        if seen.contains_key(&res.id()) {
            continue;
        }
        let data = read_resource(t, target, res).map_err(|e| e.to_string());
        if let Ok(d) = &data {
            let min = if res == ProfileResource::LIST { 0x0007 } else { 0x6D60 };
            let links = d.windows(2).map(|w| u16::from_le_bytes([w[0], w[1]])).filter(|&id| id >= min);
            queue.extend(links.filter_map(ProfileResource::new).filter(|r| !seen.contains_key(&r.id())));
        }
        seen.insert(res.id(), data);
    }
    seen
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{share, Transport};
    use std::sync::{Arc, Mutex};

    /// Serves resources in 4-byte chunks and logs every command byte.
    struct Files {
        files: BTreeMap<u16, Vec<u8>>,
        open: Option<(Vec<u8>, usize)>,
        log: Arc<Mutex<Vec<u8>>>,
    }

    impl Transport for Files {
        fn request(&mut self, p: &[u8], _: &dyn Fn(&[u8]) -> bool) -> Result<Option<Vec<u8>>, TransportError> {
            self.log.lock().unwrap().push(p[1]);
            let mut reply = vec![0x00, p[1], 0x00];
            match p[1] {
                bragi::CMD_OPEN_HANDLE => match self.files.get(&u16::from_le_bytes([p[3], p[4]])) {
                    Some(f) if self.open.is_none() => self.open = Some((f.clone(), 0)),
                    _ => reply[2] = 0x03,
                },
                bragi::CMD_PROBE_HANDLE => {
                    reply.extend([0x08, 0x0E]);
                    reply.extend((self.open.as_ref().unwrap().0.len() as u32).to_le_bytes());
                }
                bragi::CMD_READ_DATA => {
                    let (f, pos) = self.open.as_mut().unwrap();
                    let mut chunk = f[*pos..(*pos + 4).min(f.len())].to_vec();
                    *pos += chunk.len();
                    chunk.resize(4, 0);
                    reply.extend(chunk);
                }
                bragi::CMD_CLOSE_HANDLE => self.open = None,
                other => panic!("unexpected command {other:#04x}"),
            }
            Ok(Some(reply))
        }
    }

    #[test]
    fn follows_links_and_only_reads() {
        let files = BTreeMap::from([
            (0x000F, vec![0x13, 0, 1, 0, 0x07, 0]),
            (0x0007, vec![0x1E, 0xF1, 1, 0, 0, 0, 0x70, 0x6D]),
            (0x6D70, vec![0xAA, 0x62, 0x6D, 0x63, 0x6D]),
            (0x6D62, vec![0x68]),
        ]);
        let log = Arc::new(Mutex::new(Vec::new()));
        let t = share(Files { files, open: None, log: Arc::clone(&log) });
        let d = dump(&t, bragi::TARGET_SELF);
        assert_eq!(d[&0x6D70], Ok(vec![0xAA, 0x62, 0x6D, 0x63, 0x6D]));
        assert_eq!(d[&0x6D62], Ok(vec![0x68]));
        assert!(d[&0x6D63].is_err());
        assert_eq!(d.len(), 5);
        let read_only = [bragi::CMD_OPEN_HANDLE, bragi::CMD_PROBE_HANDLE, bragi::CMD_READ_DATA, bragi::CMD_CLOSE_HANDLE];
        assert!(log.lock().unwrap().iter().all(|c| read_only.contains(c)));
    }
}
