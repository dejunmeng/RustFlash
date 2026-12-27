// `flash.net.Socket`: non-blocking TCP with Flash's event model
// (Event.CONNECT / ProgressEvent.SOCKET_DATA / Event.CLOSE) and the
// ByteArray-style typed read/write surface. Connection state lives in a
// side table keyed by object id; `socket_tick` (called from the loader's
// per-frame event drain) polls the streams and queues events.

use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;

#[derive(Default)]
pub struct SocketConn {
    pub stream: Option<TcpStream>,
    /// Bytes received but not yet read by ActionScript.
    pub read_buf: Vec<u8>,
    /// Read cursor into `read_buf`.
    pub pos: usize,
    pub connected: bool,
    /// A non-blocking connect has not completed yet.
    pub connect_pending: bool,
    /// A queued event: (kind, bytes_available_at_fire).
    pub pending: Vec<SocketEvent>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SocketEvent {
    Connect,
    Data,
    Close,
}

thread_local! {
    static SOCKETS: RefCell<HashMap<u32, SocketConn>> = RefCell::new(HashMap::new());
}

pub fn with_socket<R>(id: u32, f: impl FnOnce(&mut SocketConn) -> R) -> R {
    SOCKETS.with(|m| {
        let mut map = m.borrow_mut();
        let conn = map.entry(id).or_default();
        f(conn)
    })
}

pub fn drop_socket(id: u32) {
    SOCKETS.with(|m| {
        m.borrow_mut().remove(&id);
    });
}

/// Poll every open socket: complete connections, buffer incoming data and
/// queue Connect/Data/Close events.
pub fn poll_sockets() {
    SOCKETS.with(|m| {
        let mut map = m.borrow_mut();
        for conn in map.values_mut() {
            let Some(stream) = conn.stream.as_mut() else {
                continue;
            };
            if conn.connect_pending {
                // `peer_addr` succeeding means the connect completed.
                match stream.peer_addr() {
                    Ok(_) => {
                        conn.connect_pending = false;
                        conn.connected = true;
                        conn.pending.push(SocketEvent::Connect);
                    }
                    Err(_) => {
                        if let Ok(Some(_)) = stream.take_error() {
                            conn.connect_pending = false;
                            conn.stream = None;
                            conn.pending.push(SocketEvent::Close);
                        }
                    }
                }
                continue;
            }
            // Buffer any available data.
            let mut chunk = [0u8; 16384];
            loop {
                match stream.read(&mut chunk) {
                    Ok(0) => {
                        conn.connected = false;
                        conn.stream = None;
                        conn.pending.push(SocketEvent::Close);
                        break;
                    }
                    Ok(n) => {
                        conn.read_buf.extend_from_slice(&chunk[..n]);
                        if !conn.pending.contains(&SocketEvent::Data) {
                            conn.pending.push(SocketEvent::Data);
                        }
                        if n < chunk.len() {
                            break;
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(_) => {
                        conn.connected = false;
                        conn.stream = None;
                        conn.pending.push(SocketEvent::Close);
                        break;
                    }
                }
            }
        }
    });
}

impl Avm2 {
    // -----------------------------------------------------------------
    // flash.net.Socket
    // -----------------------------------------------------------------

    /// `Socket.connect(host, port)`.
    pub fn socket_connect(
        &mut self,
        id: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let host = args
            .first()
            .map(|v| self.value_to_string(v))
            .unwrap_or_default();
        let port = args.get(1).map(|v| v.as_number()).unwrap_or(0.0) as u16;
        match TcpStream::connect((host.as_str(), port)) {
            Ok(stream) => {
                let _ = stream.set_nonblocking(true);
                let _ = stream.set_nodelay(true);
                with_socket(id.0, |conn| {
                    conn.stream = Some(stream);
                    // Flash reports `connected == false` until the connect
                    // event fires (corpus socket_connect); the event is
                    // queued once the non-blocking connect completes.
                    conn.connected = false;
                    conn.connect_pending = true;
                    conn.read_buf.clear();
                    conn.pos = 0;
                });
                Ok(Value::Undefined)
            }
            Err(_) => {
                // Flash queues a close/error; the corpus's errors case
                // reports #2002 only for operations on a dead socket.
                with_socket(id.0, |conn| {
                    conn.connected = false;
                });
                Ok(Value::Undefined)
            }
        }
    }

    /// `Socket.close()`.
    pub fn socket_close(&mut self, id: ObjId, offset: usize) -> Result<Value, Avm2Error> {
        self.socket_require(id, offset)?;
        let was_connected = with_socket(id.0, |conn| {
            conn.stream = None;
            conn.connected = false;
            !conn.read_buf.is_empty() || true
        });
        drop_socket(id.0);
        if was_connected {
            self.socket_dispatch_event(id, SocketEvent::Close)?;
        }
        Ok(Value::Undefined)
    }

    /// `Socket.flush()` — like the other operations it requires a live
    /// socket (corpus socket_errors).
    pub fn socket_flush(&mut self, id: ObjId, offset: usize) -> Result<Value, Avm2Error> {
        self.socket_require(id, offset)?;
        with_socket(id.0, |conn| {
            if let Some(stream) = conn.stream.as_mut() {
                let _ = stream.flush();
            }
        });
        Ok(Value::Undefined)
    }

    fn socket_require(&mut self, id: ObjId, offset: usize) -> Result<(), Avm2Error> {
        let ok = with_socket(id.0, |conn| conn.stream.is_some());
        if ok {
            Ok(())
        } else {
            let err = self.new_error_obj(
                "IOError",
                "Error #2002: Operation attempted on invalid socket.",
                2002,
            );
            Err(Avm2Error::Threw {
                value: err,
                offset,
            })
        }
    }

    /// Remaining buffered bytes.
    pub fn socket_bytes_available(&self, id: ObjId) -> f64 {
        with_socket(id.0, |conn| (conn.read_buf.len() - conn.pos) as f64)
    }

    /// `Socket.endian` — read the object's endian setting ("bigEndian"/
    /// "littleEndian").
    fn socket_endian(&self, id: ObjId) -> bool {
        // true = little endian
        self.heap
            .lookup(id, "endian")
            .map(|v| self.value_to_string(&v) == "littleEndian")
            .unwrap_or(false)
    }

    /// Pull `n` buffered bytes (advancing the cursor).
    fn socket_take(&mut self, id: ObjId, n: usize) -> Option<Vec<u8>> {
        with_socket(id.0, |conn| {
            if conn.read_buf.len() - conn.pos < n {
                return None;
            }
            let out = conn.read_buf[conn.pos..conn.pos + n].to_vec();
            conn.pos += n;
            if conn.pos > 65536 && conn.pos == conn.read_buf.len() {
                conn.read_buf.clear();
                conn.pos = 0;
            }
            Some(out)
        })
    }

    /// `Socket.read*` family. `kind` names the method for error messages.
    pub fn socket_read(
        &mut self,
        id: ObjId,
        kind: &str,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        self.socket_require(id, offset)?;
        let little = self.socket_endian(id);
        let take = |vm: &mut Self, n: usize| vm.socket_take(id, n);
        let f64_of = |b: &[u8], little: bool| -> f64 {
            let mut a = [0u8; 8];
            let n = b.len().min(8);
            if little {
                a[..n].copy_from_slice(&b[..n]);
                f64::from_le_bytes(a)
            } else {
                a[8 - n..].copy_from_slice(&b[..n]);
                f64::from_be_bytes(a)
            }
        };
        let f32_of = |b: &[u8], little: bool| -> f64 {
            let mut a = [0u8; 4];
            let n = b.len().min(4);
            if little {
                a[..n].copy_from_slice(&b[..n]);
                f64::from(f32::from_le_bytes(a))
            } else {
                a[4 - n..].copy_from_slice(&b[..n]);
                f64::from(f32::from_be_bytes(a))
            }
        };
        let i32_of = |b: &[u8], little: bool| -> f64 {
            let mut a = [0u8; 4];
            let n = b.len().min(4);
            if little {
                a[..n].copy_from_slice(&b[..n]);
                f64::from(i32::from_le_bytes(a))
            } else {
                a[4 - n..].copy_from_slice(&b[..n]);
                f64::from(i32::from_be_bytes(a))
            }
        };
        let u16_of = |b: &[u8], little: bool| -> f64 {
            let mut a = [0u8; 2];
            let n = b.len().min(2);
            if little {
                a[..n].copy_from_slice(&b[..n]);
                f64::from(u16::from_le_bytes(a))
            } else {
                a[2 - n..].copy_from_slice(&b[..n]);
                f64::from(u16::from_be_bytes(a))
            }
        };
        let u32_of = |b: &[u8], little: bool| -> f64 {
            let mut a = [0u8; 4];
            let n = b.len().min(4);
            if little {
                a[..n].copy_from_slice(&b[..n]);
                f64::from(u32::from_le_bytes(a))
            } else {
                a[4 - n..].copy_from_slice(&b[..n]);
                f64::from(u32::from_be_bytes(a))
            }
        };
        Ok(match kind {
            "readBoolean" => {
                let b = take(self, 1);
                Value::Bool(b.map(|b| b[0] != 0).unwrap_or(false))
            }
            "readByte" => {
                let b = take(self, 1);
                Value::Number(b.map(|b| f64::from(b[0] as i8)).unwrap_or(0.0))
            }
            "readUnsignedByte" => {
                let b = take(self, 1);
                Value::Number(b.map(|b| f64::from(b[0])).unwrap_or(0.0))
            }
            "readShort" => {
                let b = take(self, 2);
                Value::Number(
                    b.map(|b| {
                        let mut a = [0u8; 2];
                        a.copy_from_slice(&b[..2]);
                        if little {
                            f64::from(i16::from_le_bytes(a))
                        } else {
                            f64::from(i16::from_be_bytes(a))
                        }
                    })
                    .unwrap_or(0.0),
                )
            }
            "readUnsignedShort" => {
                let b = take(self, 2);
                Value::Number(b.map(|b| u16_of(&b, little)).unwrap_or(0.0))
            }
            "readInt" => {
                let b = take(self, 4);
                Value::Number(b.map(|b| i32_of(&b, little)).unwrap_or(0.0))
            }
            "readUnsignedInt" => {
                let b = take(self, 4);
                Value::Number(b.map(|b| u32_of(&b, little)).unwrap_or(0.0))
            }
            "readFloat" => {
                let b = take(self, 4);
                Value::Number(b.map(|b| f32_of(&b, little)).unwrap_or(0.0))
            }
            "readDouble" => {
                let b = take(self, 8);
                Value::Number(b.map(|b| f64_of(&b, little)).unwrap_or(0.0))
            }
            "readMultiByte" | "readUTF" | "readUTFBytes" => {
                let n = match kind {
                    // readMultiByte(length, charSet) — the length is the
                    // first argument.
                    "readMultiByte" => args.first().map(|v| v.as_number()).unwrap_or(0.0) as usize,
                    "readUTF" => take(self, 2).map(|b| u16_of(&b, little) as usize).unwrap_or(0),
                    _ => args.first().map(|v| v.as_number()).unwrap_or(0.0) as usize,
                };
                let b = take(self, n).unwrap_or_default();
                let s: String = b.iter().map(|&c| c as char).collect();
                Value::String(Rc::from(s))
            }
            "readBytes" => {
                let offset_arg = args.get(1).map(|v| v.as_number()).unwrap_or(0.0) as usize;
                let length = args.get(2).map(|v| v.as_number()).unwrap_or(-1.0);
                let avail = with_socket(id.0, |c| c.read_buf.len() - c.pos);
                let n = if length < 0.0 {
                    avail
                } else {
                    (length as usize).min(avail)
                };
                let b = take(self, n).unwrap_or_default();
                if let Some(Value::Object(dest)) = args.first().cloned() {
                    if let Some(obj) = self.heap.get_mut(dest) {
                        if let Some(ba) = obj.bytearray.as_mut() {
                            while ba.bytes.len() < offset_arg {
                                ba.bytes.push(0);
                            }
                            if ba.bytes.len() == offset_arg {
                                ba.bytes.extend_from_slice(&b);
                            } else {
                                for (i, byte) in b.iter().enumerate() {
                                    if offset_arg + i < ba.bytes.len() {
                                        ba.bytes[offset_arg + i] = *byte;
                                    } else {
                                        ba.bytes.push(*byte);
                                    }
                                }
                            }
                        }
                    }
                }
                Value::Undefined
            }
            "readObject" => {
                // AMF decode of the remaining buffer.
                let data = with_socket(id.0, |c| c.read_buf[c.pos..].to_vec());
                let encoding = self
                    .heap
                    .lookup(id, "objectEncoding")
                    .map(|v| v.as_number() as u8)
                    .unwrap_or(3);
                let decoded = if encoding == 0 {
                    crate::avm2_amf::decode_amf0(&data)
                } else {
                    crate::avm2_amf::decode_amf3(&data)
                };
                match decoded {
                    Ok((amf, used)) => {
                        let _ = self.socket_take(id, used);
                        let Some(abc) = self.abcs.first().cloned() else {
                            return Ok(Value::Null);
                        };
                        self.amf_value_to_avm(&abc, &amf, offset)?
                    }
                    Err(_) => Value::Null,
                }
            }
            _ => Value::Undefined,
        })
    }

    /// `Socket.write*` family.
    pub fn socket_write(
        &mut self,
        id: ObjId,
        kind: &str,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        self.socket_require(id, offset)?;
        let little = self.socket_endian(id);
        let mut out: Vec<u8> = Vec::new();
        match kind {
            "writeBoolean" => {
                out.push(if args.first().map(|v| v.as_bool()).unwrap_or(false) {
                    1
                } else {
                    0
                });
            }
            "writeByte" | "writeUnsignedByte" => {
                out.push(args.first().map(|v| v.as_number()).unwrap_or(0.0) as u8);
            }
            "writeShort" => {
                let n = args.first().map(|v| v.as_number()).unwrap_or(0.0) as i16;
                if little {
                    out.extend_from_slice(&n.to_le_bytes());
                } else {
                    out.extend_from_slice(&n.to_be_bytes());
                }
            }
            "writeUnsignedShort" => {
                let n = args.first().map(|v| v.as_number()).unwrap_or(0.0) as u16;
                if little {
                    out.extend_from_slice(&n.to_le_bytes());
                } else {
                    out.extend_from_slice(&n.to_be_bytes());
                }
            }
            "writeInt" => {
                let n = args.first().map(|v| v.as_number()).unwrap_or(0.0) as i32;
                if little {
                    out.extend_from_slice(&n.to_le_bytes());
                } else {
                    out.extend_from_slice(&n.to_be_bytes());
                }
            }
            "writeUnsignedInt" => {
                let n = args.first().map(|v| v.as_number()).unwrap_or(0.0) as u32;
                if little {
                    out.extend_from_slice(&n.to_le_bytes());
                } else {
                    out.extend_from_slice(&n.to_be_bytes());
                }
            }
            "writeFloat" => {
                let n = args.first().map(|v| v.as_number()).unwrap_or(0.0) as f32;
                if little {
                    out.extend_from_slice(&n.to_le_bytes());
                } else {
                    out.extend_from_slice(&n.to_be_bytes());
                }
            }
            "writeDouble" => {
                let n = args.first().map(|v| v.as_number()).unwrap_or(0.0);
                if little {
                    out.extend_from_slice(&n.to_le_bytes());
                } else {
                    out.extend_from_slice(&n.to_be_bytes());
                }
            }
            "writeUTF" | "writeUTFBytes" | "writeMultiByte" => {
                let s = args.first().map(|v| self.value_to_string(v)).unwrap_or_default();
                let bytes: Vec<u8> = s.bytes().collect();
                if kind == "writeUTF" {
                    if bytes.len() > 65536 {
                        let err = self.new_error_obj(
                            "RangeError",
                            "Error #2006: Cannot write string over 65536 bytes.",
                            2006,
                        );
                        return Err(Avm2Error::Threw {
                            value: err,
                            offset,
                        });
                    }
                    let n = bytes.len() as u16;
                    out.extend_from_slice(&n.to_be_bytes());
                }
                out.extend_from_slice(&bytes);
            }
            "writeBytes" => {
                if let Some(Value::Object(src)) = args.first().cloned() {
                    if let Some(bytes) = self
                        .heap
                        .get(src)
                        .and_then(|o| o.bytearray.as_ref())
                        .map(|b| b.bytes.clone())
                    {
                        out.extend_from_slice(&bytes);
                    }
                }
            }
            "writeObject" => {
                let encoding = self
                    .heap
                    .lookup(id, "objectEncoding")
                    .map(|v| v.as_number() as u8)
                    .unwrap_or(3);
                if let Some(v) = args.first() {
                    let amf = self.avm_value_to_amf(v);
                    let bytes = if encoding == 0 {
                        crate::avm2_amf::encode_amf0(&amf)
                    } else {
                        crate::avm2_amf::encode_amf3(&amf)
                    };
                    out.extend_from_slice(&bytes);
                }
            }
            _ => {}
        }
        with_socket(id.0, |conn| {
            if let Some(stream) = conn.stream.as_mut() {
                let _ = stream.write_all(&out);
            }
        });
        Ok(Value::Undefined)
    }

    /// Fire queued socket events (called from the loader's frame drain).
    pub fn socket_tick(&mut self) -> Result<(), Avm2Error> {
        poll_sockets();
        let ids: Vec<ObjId> = SOCKETS.with(|m| m.borrow().keys().map(|k| ObjId(*k)).collect());
        for id in ids {
            let events = with_socket(id.0, |conn| std::mem::take(&mut conn.pending));
            for ev in events {
                self.socket_dispatch_event(id, ev)?;
            }
        }
        Ok(())
    }

    fn socket_dispatch_event(&mut self, id: ObjId, ev: SocketEvent) -> Result<(), Avm2Error> {
        let Some(abc) = self.abcs.first().cloned() else {
            return Ok(());
        };
        match ev {
            SocketEvent::Connect => {
                with_socket(id.0, |c| c.connected = true);
                self.heap.set_prop(id, Rc::from("connected"), Value::Bool(true));
                self.dispatch_bare_event_class(&abc, id, "Event", "connect", false, false, &[])?;
            }
            SocketEvent::Close => {
                self.dispatch_bare_event_class(&abc, id, "Event", "close", false, false, &[])?;
            }
            SocketEvent::Data => {
                let avail = with_socket(id.0, |c| (c.read_buf.len() - c.pos) as f64);
                self.dispatch_bare_event_class(
                    &abc,
                    id,
                    "ProgressEvent",
                    "socketData",
                    false,
                    false,
                    &[("bytesLoaded", Value::Number(avail)), ("bytesTotal", Value::Number(0.0))],
                )?;
            }
        }
        Ok(())
    }
}
