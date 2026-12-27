//! AMF0 / AMF3 binary serialization used by `flash.utils.ByteArray`.
//!
//! This is a clean-room implementation of the Adobe AMF 0 and AMF 3 wire
//! formats (including the extensions used by Flash Player for vectors and
//! dictionaries).  It is intentionally independent of the rest of the AVM2:
//! the engine converts between `AmfValue` and AVM values.

include!("avm2_amf/codec.rs");
include!("avm2_amf/tests.rs");
