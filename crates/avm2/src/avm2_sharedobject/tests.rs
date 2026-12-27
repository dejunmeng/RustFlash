#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn roundtrip(version: AmfVersion, value: &AmfValue) -> AmfValue {
        let bytes = encode_value(version, value).unwrap();
        let (decoded, consumed) = decode_value(version, &bytes).unwrap();
        assert_eq!(consumed, bytes.len());
        decoded
    }

    fn manager() -> SharedObjectManager {
        SharedObjectManager::new(
            Box::new(MemoryStorage::new(1024 * 1024)),
            "https://foo.com/folder/game.swf",
            true,
        )
    }

    // -- AMF codec ---------------------------------------------------------------

    #[test]
    fn amf0_scalars_roundtrip() {
        assert_eq!(roundtrip(AmfVersion::Amf0, &AmfValue::Number(3.14)), AmfValue::Number(3.14));
        assert_eq!(roundtrip(AmfVersion::Amf0, &AmfValue::Bool(true)), AmfValue::Bool(true));
        assert_eq!(roundtrip(AmfVersion::Amf0, &AmfValue::Bool(false)), AmfValue::Bool(false));
        assert_eq!(roundtrip(AmfVersion::Amf0, &AmfValue::String("hi".to_string())), AmfValue::String("hi".to_string()));
        assert_eq!(roundtrip(AmfVersion::Amf0, &AmfValue::Null), AmfValue::Null);
        assert_eq!(roundtrip(AmfVersion::Amf0, &AmfValue::Undefined), AmfValue::Undefined);
    }

    #[test]
    fn amf0_containers_roundtrip() {
        let object = AmfValue::Object(vec![
            ("a".to_string(), AmfValue::Number(1.0)),
            ("b".to_string(), AmfValue::String("x".to_string())),
        ]);
        assert_eq!(roundtrip(AmfVersion::Amf0, &object), object);
        let array = AmfValue::Array(vec![
            AmfValue::Number(1.0),
            AmfValue::String("two".to_string()),
            AmfValue::Bool(true),
        ]);
        assert_eq!(roundtrip(AmfVersion::Amf0, &array), array);
    }

    #[test]
    fn amf0_date_xml_and_long_string() {
        assert_eq!(roundtrip(AmfVersion::Amf0, &AmfValue::Date(12345.0)), AmfValue::Date(12345.0));
        assert_eq!(
            roundtrip(AmfVersion::Amf0, &AmfValue::Xml("<a/>".to_string())),
            AmfValue::Xml("<a/>".to_string())
        );
        let long = AmfValue::String("x".repeat(70000));
        let bytes = encode_value(AmfVersion::Amf0, &long).unwrap();
        assert_eq!(bytes[0], 0x0C); // long string marker
        assert_eq!(roundtrip(AmfVersion::Amf0, &long), long);
    }

    #[test]
    fn amf0_integer_encodes_as_number_and_bytearray_unsupported() {
        let bytes = encode_value(AmfVersion::Amf0, &AmfValue::Integer(42)).unwrap();
        assert_eq!(bytes[0], 0x00);
        let (decoded, _) = decode_value(AmfVersion::Amf0, &bytes).unwrap();
        assert_eq!(decoded, AmfValue::Number(42.0));
        let err = encode_value(AmfVersion::Amf0, &AmfValue::ByteArray(vec![1, 2])).unwrap_err();
        assert!(matches!(err, AmfError::UnsupportedType(_)));
    }

    #[test]
    fn amf3_scalars_roundtrip() {
        assert_eq!(roundtrip(AmfVersion::Amf3, &AmfValue::Undefined), AmfValue::Undefined);
        assert_eq!(roundtrip(AmfVersion::Amf3, &AmfValue::Null), AmfValue::Null);
        assert_eq!(roundtrip(AmfVersion::Amf3, &AmfValue::Bool(true)), AmfValue::Bool(true));
        assert_eq!(roundtrip(AmfVersion::Amf3, &AmfValue::Number(2.5)), AmfValue::Number(2.5));
        assert_eq!(
            roundtrip(AmfVersion::Amf3, &AmfValue::String("hello".to_string())),
            AmfValue::String("hello".to_string())
        );
    }

    #[test]
    fn amf3_integer_biased_encoding() {
        // flash-lso semantics: bias +0x20000000, mask to 29 bits.
        assert_eq!(
            encode_value(AmfVersion::Amf3, &AmfValue::Integer(30)).unwrap(),
            vec![0x04, 30]
        );
        assert_eq!(
            encode_value(AmfVersion::Amf3, &AmfValue::Integer(-5)).unwrap(),
            vec![0x04, 0xFF, 0xFF, 0xFF, 0xFB]
        );
        for value in [0, 1, 30, 1000, -1, -5, -1000, 0x0FFF_FFFF, -0x0FFF_FFFF] {
            assert_eq!(
                roundtrip(AmfVersion::Amf3, &AmfValue::Integer(value)),
                AmfValue::Integer(value),
                "value: {value}"
            );
        }
    }

    #[test]
    fn amf3_containers_roundtrip() {
        let object = AmfValue::Object(vec![
            ("score".to_string(), AmfValue::Integer(100)),
            ("name".to_string(), AmfValue::String("player".to_string())),
        ]);
        assert_eq!(roundtrip(AmfVersion::Amf3, &object), object);
        let array = AmfValue::Array(vec![AmfValue::Integer(1), AmfValue::Null]);
        assert_eq!(roundtrip(AmfVersion::Amf3, &array), array);
        assert_eq!(
            roundtrip(AmfVersion::Amf3, &AmfValue::ByteArray(vec![1, 2, 3])),
            AmfValue::ByteArray(vec![1, 2, 3])
        );
        assert_eq!(roundtrip(AmfVersion::Amf3, &AmfValue::Date(999.0)), AmfValue::Date(999.0));
        assert_eq!(
            roundtrip(AmfVersion::Amf3, &AmfValue::Xml("<x/>".to_string())),
            AmfValue::Xml("<x/>".to_string())
        );
    }

    #[test]
    fn u29_roundtrip_boundaries() {
        for value in [0u32, 1, 127, 128, 16383, 16384, 2097151, 2097152, 0x1FFF_FFFF] {
            let mut out = Vec::new();
            write_u29(&mut out, value);
            let mut pos = 0;
            assert_eq!(read_u29(&out, &mut pos).unwrap(), value, "value: {value}");
            assert_eq!(pos, out.len());
        }
    }

    #[test]
    fn amf_decode_errors() {
        assert!(decode_value(AmfVersion::Amf3, &[]).is_err());
        assert!(decode_value(AmfVersion::Amf3, &[0x05, 0x00]).is_err()); // truncated double
        assert!(decode_value(AmfVersion::Amf0, &[]).is_err());
        // AMF3 string reference (even header) is rejected.
        assert!(decode_value(AmfVersion::Amf3, &[0x06, 0x02]).is_err());
        // Unknown marker.
        assert!(decode_value(AmfVersion::Amf3, &[0x7F]).is_err());
    }

    #[test]
    fn amf_depth_cap() {
        let mut value = AmfValue::Null;
        for _ in 0..300 {
            value = AmfValue::Array(vec![value]);
        }
        let err = encode_value(AmfVersion::Amf0, &value).unwrap_err();
        assert_eq!(err, AmfError::TooDeep);
    }

    // -- LSO -------------------------------------------------------------------------

    #[test]
    fn lso_roundtrip_both_versions() {
        for version in [AmfVersion::Amf0, AmfVersion::Amf3] {
            let lso = Lso::new(
                "foo.com/game.swf/soname",
                version,
                vec![
                    ("score".to_string(), AmfValue::Number(100.0)),
                    ("name".to_string(), AmfValue::String("player".to_string())),
                ],
            );
            let bytes = encode_lso(&lso).unwrap();
            let decoded = decode_lso(&bytes).unwrap();
            assert_eq!(decoded, lso);
        }
    }

    #[test]
    fn lso_decode_errors() {
        assert!(decode_lso(&[]).is_err());
        assert!(decode_lso(&[9, 0x06, 0x00]).is_err()); // bad version byte
        let lso = Lso::new("n", AmfVersion::Amf3, vec![]);
        let mut bytes = encode_lso(&lso).unwrap();
        bytes.push(0x00); // trailing byte
        assert!(decode_lso(&bytes).is_err());
    }

    // -- storage key -------------------------------------------------------------------

    #[test]
    fn key_computation_valid() {
        assert_eq!(
            local_shared_object_key("https://foo.com/folder/game.swf", "soname", None, false),
            Some("foo.com/folder/game.swf/soname".to_string())
        );
        assert_eq!(
            local_shared_object_key("http://localhost/game.swf", "soname", None, false),
            Some("#localhost/game.swf/soname".to_string())
        );
        assert_eq!(
            local_shared_object_key("file:///C:/game.swf", "soname", None, false),
            Some("localhost/game.swf/soname".to_string())
        );
    }

    #[test]
    fn key_computation_rejections() {
        // Invalid name characters.
        for name in ["a b", "a:b", "a?b", "a#b", "a%b"] {
            assert_eq!(
                local_shared_object_key("https://foo.com/game.swf", name, None, false),
                None,
                "name: {name}"
            );
        }
        // Secure from a non-HTTPS origin.
        assert_eq!(
            local_shared_object_key("http://foo.com/game.swf", "soname", None, true),
            None
        );
        assert!(local_shared_object_key("https://foo.com/game.swf", "soname", None, true).is_some());
        // Empty or non-prefix localPath.
        assert_eq!(
            local_shared_object_key("https://foo.com/folder/game.swf", "soname", Some(""), false),
            None
        );
        assert_eq!(
            local_shared_object_key("https://foo.com/folder/game.swf", "soname", Some("other"), false),
            None
        );
        assert_eq!(
            local_shared_object_key("https://foo.com/folder/game.swf", "soname", Some("folder/sub"), false),
            None
        );
        // localPath with slashes is normalized and must prefix the path.
        assert_eq!(
            local_shared_object_key("https://foo.com/folder/game.swf", "soname", Some("/folder/"), false),
            Some("foo.com/folder/soname".to_string())
        );
        // Unparseable URL.
        assert_eq!(
            local_shared_object_key("not a url", "soname", None, false),
            None
        );
    }

    #[test]
    fn key_computation_special_names() {
        // Slash-containing names get a '#' prefix.
        assert_eq!(
            local_shared_object_key("https://foo.com/folder/game.swf", "a/b", None, false),
            Some("foo.com/folder/game.swf/#a/b".to_string())
        );
        // Dot segments are rejected; a slash-containing name gets a
        // '#' prefix first, which neutralizes the dot check (this
        // matches Ruffle's behavior).
        assert_eq!(
            local_shared_object_key("https://foo.com/folder/game.swf", "../evil", None, false),
            Some("foo.com/folder/game.swf/#../evil".to_string())
        );
        assert_eq!(
            local_shared_object_key("https://foo.com/folder/game.swf", ".hidden", None, false),
            None
        );
    }

    // -- SharedObjectManager -------------------------------------------------------------

    #[test]
    fn get_local_creates_and_caches() {
        let mut manager = manager();
        let key = manager.get_local("soname", None, false).unwrap();
        assert_eq!(key, "foo.com/folder/game.swf/soname");
        assert!(manager.object(&key).is_some());
        // Repeated calls return the cached instance.
        manager.set_property(&key, "score", AmfValue::Integer(5)).unwrap();
        let key2 = manager.get_local("soname", None, false).unwrap();
        assert_eq!(key, key2);
        assert_eq!(
            manager.object(&key2).unwrap().get("score"),
            Some(&AmfValue::Integer(5))
        );
    }

    #[test]
    fn get_local_errors() {
        let mut manager = manager();
        let err = manager.get_local("a b", None, false).unwrap_err();
        assert_eq!(err.error_id(), 2134);
        assert_eq!(err.message(), "Cannot create SharedObject.");
        let mut no_network = SharedObjectManager::new(
            Box::new(MemoryStorage::new(1024)),
            "https://foo.com/game.swf",
            false,
        );
        let err = no_network.get_local("soname", None, false).unwrap_err();
        assert_eq!(err.error_id(), 2146);
        assert!(err.message().contains("Security sandbox violation"));
    }

    #[test]
    fn get_local_loads_persisted_data() {
        let mut manager = manager();
        let key = "foo.com/folder/game.swf/soname";
        let lso = Lso::new(
            key,
            AmfVersion::Amf3,
            vec![("score".to_string(), AmfValue::Number(100.0))],
        );
        let bytes = encode_lso(&lso).unwrap();
        manager
            .storage
            .put(key, &bytes);
        let loaded_key = manager.get_local("soname", None, false).unwrap();
        assert_eq!(loaded_key, key);
        assert_eq!(
            manager.object(&key).unwrap().get("score"),
            Some(&AmfValue::Number(100.0))
        );
    }

    #[test]
    fn size_empty_and_with_data() {
        let mut manager = manager();
        let key = manager.get_local("soname", None, false).unwrap();
        assert_eq!(manager.size(&key).unwrap(), 0);
        manager.set_property(&key, "score", AmfValue::Integer(5)).unwrap();
        let size = manager.size(&key).unwrap();
        assert!(size > 0);
        let object = manager.object(&key).unwrap();
        let lso = object.to_lso().unwrap();
        assert_eq!(size, encode_lso(&lso).unwrap().len());
    }

    #[test]
    fn flush_empty_body_not_written() {
        let mut manager = manager();
        let key = manager.get_local("soname", None, false).unwrap();
        let status = manager.flush(&key, 0).unwrap();
        assert_eq!(status, FlushStatus::Flushed);
        assert_eq!(status.as_str(), "flushed");
        assert!(manager.storage.get(&key).is_none());
        let events = &manager.object(&key).unwrap().event_log;
        assert!(events.contains(&SharedObjectEvent::flush_success()));
    }

    #[test]
    fn flush_writes_and_clears_dirty() {
        let mut manager = manager();
        let key = manager.get_local("soname", None, false).unwrap();
        manager.set_property(&key, "score", AmfValue::Integer(5)).unwrap();
        assert!(manager.object(&key).unwrap().dirty);
        let status = manager.flush(&key, 0).unwrap();
        assert_eq!(status, FlushStatus::Flushed);
        assert!(!manager.object(&key).unwrap().dirty);
        let bytes = manager.storage.get(&key).unwrap();
        let decoded = decode_lso(&bytes).unwrap();
        assert_eq!(decoded.body, vec![("score".to_string(), AmfValue::Integer(5))]);
    }

    #[test]
    fn flush_storage_failure_raises_2130() {
        let mut manager = manager();
        manager.storage.put("probe", &[0]);
        // Force failures.
        let mut storage = MemoryStorage::new(1024);
        storage.fail_puts = true;
        manager.storage = Box::new(storage);
        let key = manager.get_local("soname", None, false).unwrap();
        manager.set_property(&key, "score", AmfValue::Integer(5)).unwrap();
        let err = manager.flush(&key, 0).unwrap_err();
        assert_eq!(err.error_id(), 2130);
        assert_eq!(err.message(), "Unable to flush SharedObject.");
        let events = &manager.object(&key).unwrap().event_log;
        assert!(events.contains(&SharedObjectEvent::flush_failed()));
    }

    #[test]
    fn flush_pending_when_space_insufficient() {
        let mut manager = SharedObjectManager::new(
            Box::new(MemoryStorage::new(100)),
            "https://foo.com/game.swf",
            true,
        );
        let key = manager.get_local("soname", None, false).unwrap();
        manager.set_property(&key, "score", AmfValue::Integer(5)).unwrap();
        let status = manager.flush(&key, 200).unwrap();
        assert_eq!(status, FlushStatus::Pending);
        assert_eq!(status.as_str(), "pending");
        assert!(manager.storage.get(&key).is_none());
        let events = &manager.object(&key).unwrap().event_log;
        assert!(events.contains(&SharedObjectEvent::flush_pending()));
    }

    #[test]
    fn flush_dispatches_client_handler() {
        let mut manager = manager();
        let key = manager.get_local("soname", None, false).unwrap();
        manager.set_property(&key, "score", AmfValue::Integer(5)).unwrap();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let seen_clone = seen.clone();
        manager
            .object_mut(&key)
            .unwrap()
            .set_client(Some(Box::new(move |event| {
                seen_clone.borrow_mut().push(event.code.clone());
            })));
        manager.flush(&key, 0).unwrap();
        assert_eq!(
            seen.borrow().as_slice(),
            &["SharedObject.Flush.Success".to_string()]
        );
    }

    #[test]
    fn clear_resets_data_and_storage() {
        let mut manager = manager();
        let key = manager.get_local("soname", None, false).unwrap();
        manager.set_property(&key, "score", AmfValue::Integer(5)).unwrap();
        manager.flush(&key, 0).unwrap();
        assert!(manager.storage.get(&key).is_some());
        manager.clear(&key).unwrap();
        assert!(manager.object(&key).unwrap().data.is_empty());
        assert!(manager.storage.get(&key).is_none());
    }

    #[test]
    fn close_is_stub_and_set_dirty() {
        let mut manager = manager();
        let key = manager.get_local("soname", None, false).unwrap();
        manager.set_property(&key, "score", AmfValue::Integer(5)).unwrap();
        manager.close(&key).unwrap();
        // Ruffle stub semantics: close is a no-op.
        assert!(manager.object(&key).unwrap().get("score").is_some());
        manager.set_dirty(&key).unwrap();
        assert!(manager.object(&key).unwrap().dirty);
        assert!(manager.close("missing").is_err());
    }

    #[test]
    fn get_remote_stub() {
        let mut manager = manager();
        let key = manager.get_remote("remoteSoname").unwrap();
        assert_eq!(key, "remoteSoname");
        let object = manager.object(&key).unwrap();
        assert!(object.is_remote);
        let err = manager.flush(&key, 0).unwrap_err();
        assert_eq!(err.error_id(), 2130);
        let events = &manager.object(&key).unwrap().event_log;
        assert!(events.contains(&SharedObjectEvent::flush_failed()));
        let err = manager.get_remote("").unwrap_err();
        assert_eq!(err.error_id(), 2085);
    }

    #[test]
    fn object_encoding_selects_amf_version() {
        let mut manager = manager();
        let key = manager.get_local("soname", None, false).unwrap();
        manager.set_property(&key, "score", AmfValue::Integer(5)).unwrap();
        let amf3_size = manager.size(&key).unwrap();
        manager.set_object_encoding(&key, AmfVersion::Amf0).unwrap();
        assert_eq!(manager.object(&key).unwrap().object_encoding, AmfVersion::Amf0);
        let amf0_size = manager.size(&key).unwrap();
        assert!(amf0_size > 0);
        assert_ne!(amf3_size, amf0_size);
        // Flush persists with the selected encoding.
        manager.flush(&key, 0).unwrap();
        let bytes = manager.storage.get(&key).unwrap();
        assert_eq!(bytes[0], 0); // AMF0 version byte
        assert_eq!(decode_lso(&bytes).unwrap().version, AmfVersion::Amf0);
    }

    // -- LocalConnection -------------------------------------------------------------------

    #[test]
    fn lc_connect_send_delivers() {
        let mut manager = LocalConnectionManager::new(true);
        let (id1, ok1) = manager.connect("http://foo.com", "conn1").unwrap();
        assert!(ok1);
        let (id2, ok2) = manager.connect("http://foo.com", "conn2").unwrap();
        assert!(ok2);
        manager
            .send(
                "http://foo.com",
                "conn1",
                "onMessage",
                vec![AmfValue::String("hi".to_string())],
            )
            .unwrap();
        let endpoint = manager.endpoint(id1).unwrap();
        assert_eq!(endpoint.received.len(), 1);
        assert_eq!(endpoint.received[0].method, "onMessage");
        assert_eq!(
            endpoint.received[0].args,
            vec![AmfValue::String("hi".to_string())]
        );
        assert!(endpoint.event_log.contains(&LcEvent::Message("onMessage".to_string())));
        // The other endpoint received nothing.
        assert!(manager.endpoint(id2).unwrap().received.is_empty());
    }

    #[test]
    fn lc_connect_duplicate_and_while_connected() {
        let mut manager = LocalConnectionManager::new(true);
        let (_id1, ok1) = manager.connect("http://foo.com", "conn1").unwrap();
        assert!(ok1);
        let (_id2, ok2) = manager.connect("http://foo.com", "conn1").unwrap();
        assert!(!ok2); // name already in use
        let (id3, ok3) = manager.connect("http://foo.com", "conn3").unwrap();
        assert!(ok3);
        assert!(!manager.connect_endpoint(id3, "other").unwrap());
    }

    #[test]
    fn lc_send_validation_errors() {
        let mut manager = LocalConnectionManager::new(true);
        let err = manager.connect("http://foo.com", "").unwrap_err();
        assert_eq!(err.error_id(), 2085);
        assert_eq!(err.message(), "Parameter connectionName must be non-empty string.");
        let err = manager.send("http://foo.com", "", "m", vec![]).unwrap_err();
        assert_eq!(err.error_id(), 2085);
        let err = manager.send("http://foo.com", "c", "", vec![]).unwrap_err();
        assert_eq!(err.error_id(), 2085);
        assert_eq!(err.message(), "Parameter methodName must be non-empty string.");
        for reserved in ["send", "connect", "close", "allowDomain", "allowInsecureDomain", "domain"] {
            let err = manager.send("http://foo.com", "c", reserved, vec![]).unwrap_err();
            assert_eq!(err.error_id(), 2004, "method: {reserved}");
            assert_eq!(err.message(), "One of the parameters is invalid.");
        }
    }

    #[test]
    fn lc_send_unknown_dropped_and_close() {
        let mut manager = LocalConnectionManager::new(true);
        manager.send("http://foo.com", "nope", "m", vec![]).unwrap();
        assert_eq!(manager.bus.dropped, 1);
        let (id, _) = manager.connect("http://foo.com", "conn1").unwrap();
        manager.close(id).unwrap();
        let endpoint = manager.endpoint(id).unwrap();
        assert!(endpoint.closed);
        assert!(endpoint.event_log.contains(&LcEvent::Closed));
        // After close, sends to the name are dropped.
        manager.send("http://foo.com", "conn1", "m", vec![]).unwrap();
        assert_eq!(manager.bus.dropped, 2);
    }

    #[test]
    fn lc_networking_disabled() {
        let mut manager = LocalConnectionManager::new(false);
        let err = manager.connect("http://foo.com", "conn1").unwrap_err();
        assert_eq!(err.error_id(), 2146);
        let err = manager.send("http://foo.com", "conn1", "m", vec![]).unwrap_err();
        assert_eq!(err.error_id(), 2146);
    }

    // -- Socket ------------------------------------------------------------------------------

    #[test]
    fn socket_connect_write_read() {
        let mut socket = Socket::new();
        socket.connect("127.0.0.1", 1234).unwrap();
        assert!(socket.connected);
        assert_eq!(socket.host, "127.0.0.1");
        assert_eq!(socket.port, 1234);
        assert!(socket.events.contains(&SocketEvent::Connect));
        socket.write_utf("hi").unwrap();
        socket.write_byte(0x41).unwrap();
        assert_eq!(socket.write_buffer, vec![0x00, 0x02, b'h', b'i', 0x41]);
        let written = socket.write_buffer.clone();
        socket.feed_read(&written);
        assert_eq!(socket.bytes_available(), 5);
        assert_eq!(socket.read_utf().unwrap(), "hi");
        assert_eq!(socket.read_byte().unwrap(), 0x41);
        assert_eq!(socket.bytes_available(), 0);
    }

    #[test]
    fn socket_errors_and_close() {
        let mut socket = Socket::new();
        let err = socket.connect("", 80).unwrap_err();
        assert_eq!(err.error_id(), 2004);
        assert_eq!(err.message(), "One of the parameters is invalid.");
        // Not connected: writes and reads fail.
        let err = socket.write_utf("x").unwrap_err();
        assert!(matches!(err, SharedObjectError::NotConnected));
        let err = socket.read_utf().unwrap_err();
        assert!(matches!(err, SharedObjectError::NotConnected));
        socket.connect("127.0.0.1", 80).unwrap();
        // Truncated read.
        socket.feed_read(&[0x00]);
        let err = socket.read_utf().unwrap_err();
        assert!(matches!(err, SharedObjectError::NotEnoughData));
        socket.close();
        assert!(!socket.connected);
        assert!(socket.events.contains(&SocketEvent::Close));
        let err = socket.write_byte(1).unwrap_err();
        assert!(matches!(err, SharedObjectError::NotConnected));
    }

    #[test]
    fn amf0_ecma_array_decode() {
        // Hand-crafted ECMA array: count 1, one property "a" = 1.0.
        let mut bytes = vec![0x08, 0x00, 0x00, 0x00, 0x01];
        bytes.extend_from_slice(&[0x00, 0x01, b'a']);
        bytes.push(0x00);
        bytes.extend_from_slice(&1.0f64.to_be_bytes());
        bytes.extend_from_slice(&[0x00, 0x00, 0x09]);
        let (value, consumed) = decode_value(AmfVersion::Amf0, &bytes).unwrap();
        assert_eq!(consumed, bytes.len());
        assert_eq!(
            value,
            AmfValue::Object(vec![("a".to_string(), AmfValue::Number(1.0))])
        );
    }

    #[test]
    fn amf3_non_dynamic_object_decode() {
        // Traits 0x13: attr_count 1, not dynamic, inline marker.
        let bytes = vec![0x0A, 0x13, 0x01, 0x03, b'a', 0x04, 0x01];
        let (value, consumed) = decode_value(AmfVersion::Amf3, &bytes).unwrap();
        assert_eq!(consumed, bytes.len());
        assert_eq!(
            value,
            AmfValue::Object(vec![("a".to_string(), AmfValue::Integer(1))])
        );
    }

    #[test]
    fn amf3_externalizable_rejected() {
        // Traits 0x07: externalizable bit set.
        let err = decode_value(AmfVersion::Amf3, &[0x0A, 0x07]).unwrap_err();
        assert!(matches!(err, AmfError::UnsupportedType(_)));
    }

    #[test]
    fn sharedobject_data_remove() {
        let mut manager = manager();
        let key = manager.get_local("soname", None, false).unwrap();
        manager.set_property(&key, "a", AmfValue::Integer(1)).unwrap();
        manager.set_property(&key, "b", AmfValue::Integer(2)).unwrap();
        assert_eq!(manager.object(&key).unwrap().data.len(), 2);
        assert!(manager.object_mut(&key).unwrap().remove("a"));
        assert_eq!(manager.object(&key).unwrap().data.len(), 1);
        assert!(!manager.object_mut(&key).unwrap().remove("zzz"));
    }

    #[test]
    fn manager_unknown_key_errors() {
        let mut manager = manager();
        assert!(manager.size("missing").is_err());
        assert!(manager.flush("missing", 0).is_err());
        assert!(manager.clear("missing").is_err());
        assert!(manager
            .set_property("missing", "a", AmfValue::Null)
            .is_err());
        assert!(manager.set_dirty("missing").is_err());
        let err = manager.size("missing").unwrap_err();
        assert_eq!(err.error_id(), 2134);
    }

    #[test]
    fn lc_domain_and_connect_event() {
        let mut manager = LocalConnectionManager::new(true);
        let (id, ok) = manager.connect("http://foo.com", "conn1").unwrap();
        assert!(ok);
        let endpoint = manager.endpoint(id).unwrap();
        assert_eq!(endpoint.domain(), "http://foo.com");
        assert_eq!(endpoint.connection_name.as_deref(), Some("conn1"));
        assert!(endpoint
            .event_log
            .contains(&LcEvent::Connected("conn1".to_string())));
    }

    #[test]
    fn socket_feed_read_events() {
        let mut socket = Socket::new();
        socket.connect("127.0.0.1", 80).unwrap();
        socket.feed_read(&[1, 2, 3]);
        assert!(socket.events.contains(&SocketEvent::Data(3)));
        assert_eq!(socket.bytes_available(), 3);
        assert_eq!(socket.read_byte().unwrap(), 1);
        assert_eq!(socket.bytes_available(), 2);
    }
}
