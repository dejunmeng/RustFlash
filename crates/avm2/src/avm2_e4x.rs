//! Clean-room AVM2/E4X XML + XMLList engine: an XML parser with
//! namespace-scope handling, ECMA-357 serialization, and the
//! XML/XMLList behaviour exercised by the Ruffle `xml_*` corpus
//! tests (`tools/ruffle_ref/tests/tests/swfs/avm2/xml*`).
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_e4x.rs`.
//!
//! Model notes:
//! * Nodes are shared `Rc<RefCell<Node>>` values with a `Weak`
//!   parent link, mirroring Flash's node identity (`a.x[0] ===
//!   b.x[0]` for the same node reached through different queries).
//! * `xmlns` / `xmlns:prefix` declarations are consumed into the
//!   namespace scope at parse time and re-emitted on
//!   serialization; they are not queryable attributes.
//! * Parsing honours `XmlSettings` (ignore whitespace-only text,
//!   comments, processing instructions), matching Flash defaults,
//!   and decodes entities leniently (dangling `&` and unknown
//!   entity names pass through literally, corpus
//!   `xml_unescaping`).
//! * Query name strings match by local name only (the common
//!   ECMA-357 behaviour when `explicit_use_namespace` is false);
//!   `QName` arguments match by `(uri, local_name)`.
//! * Errors carry the Flash `errorID` and the exact playerglobal
//!   message (#1085, #1087, #1088, #1090-#1097, #1104, #1117,
//!   #1050).
//! * The value layer (`XmlValue`, `xml_new`/`xml_cast`,
//!   `xml_list_new`/`xml_list_cast`, `xml_add`) models the
//!   `new XML`/`XML`/`new XMLList`/`XMLList` constructors and the
//!   `+` operator, including copy-vs-identity semantics.
//! * Mutation (`append_child_node`, `insert_child_at`,
//!   `node_set_children`, `node_set_attribute`, `node_delete_property`)
//!   and the property layer (`node_get_property`,
//!   `node_set_property`, `node_has_own_property`, `node_enumerate`)
//!   follow ECMA-357 [[Put]]/[[Delete]]; `move_semantics = false`
//!   reproduces the SWF <= 20 copy-instead-of-move behaviour of
//!   `appendChild` (corpus `xml_appendchild_swf_v21`).
//! * Equality: `node_equals` is structural (namespace URI + local
//!   name, ordered children, unordered attributes), `node_abstract_eq`
//!   implements the ECMA-357 abstract equality with one XML side,
//!   and `value_strict_eq` compares identity.
//! * Live XMLList target-object reevaluation (Flash's `[[ResolveValue]]`
//!   machinery) and renderer/notification concerns are host-layer
//!   responsibilities; `XmlList` is a snapshot of node references.

include!("avm2_e4x/xml_dom.rs");
include!("avm2_e4x/xml_operations.rs");
