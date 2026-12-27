//! Clean-room, std-only model of `flash.net.SharedObject` (with
//! `SharedObjectFlushStatus`) plus minimal `flash.net.LocalConnection`
//! and `flash.net.Socket` support, for AVM2 integration.
//!
//! ## Integration hooks (for `src/avm2.rs`)
//! * `SharedObjectManager` is the host-facing hub: `get_local` /
//!   `get_remote` / `flush` / `size` / `clear` / `close` / `set_dirty` /
//!   `set_property` / `data` operate on named shared objects and keep
//!   the identity cache (`getLocal` returns the same instance for the
//!   same full name) plus the persistent storage backend.
//! * `local_shared_object_key` ports Ruffle's storage-key computation
//!   (invalid characters, secure/HTTPS check, per-domain sandboxing,
//!   `localPath` prefix validation, `#` prefix for slash-containing
//!   names, `.`-segment rejection).
//! * `AmfValue` / `encode_value` / `decode_value` / `encode_lso` /
//!   `decode_lso` provide a self-contained AMF0/AMF3-like
//!   serialization model for `SharedObject.data` (LSO bodies). The
//!   LSO framing here is a documented simplification, not byte
//!   compatible with `.sol` files; swap in the full AMF codec when
//!   integrating.
//! * `LocalConnectionManager` / `LocalConnectionBus` model the
//!   in-memory LocalConnection message bus; `Socket` models the
//!   connection state machine and UTF-8 framing.
//!
//! Semantics derived from Ruffle (read-only reference):
//! `getLocal` caches instances by full name and loads persisted LSO
//! data; `flush` returns `"flushed"` (empty bodies are not written)
//! or `"pending"`, and raises #2130 on storage failure; `size()`
//! returns 0 for empty bodies and the serialized byte length
//! otherwise; `clear()` resets data and removes the storage key;
//! `close()` is a stub; errors #2004/#2007/#2085/#2130/#2134/#2146
//! carry the playerglobal messages.

include!("avm2_sharedobject/shared_object_model.rs");
include!("avm2_sharedobject/tests.rs");
