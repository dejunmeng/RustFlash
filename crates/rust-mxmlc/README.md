# rust-mxmlc

`MXML → IR → rustflash-flex typed_ui` source generator.

It generates a compilable `State / Message / update / view / program` Rust skeleton from an
MXML file, sharing the same component catalog as the FlexUI visual designer and the runtime
`load_mxml` parser.

## Usage

Recommended: generate once and commit the generated source (do **not** let a `build.rs`
silently overwrite `src/`, because that causes incremental-build churn and hides changes
from code review):

```bash
# Print to stdout
cargo run -p rust-mxmlc -- gen ui.mxml

# Commit generated file
cargo run -p rust-mxmlc -- gen ui.mxml -o src/ui_gen.rs

# Layout strategy: pixel (default) or flow
cargo run -p rust-mxmlc -- gen ui.mxml -o src/ui_gen.rs --layout flow

# CI freshness check (exit 1 when the committed file is stale)
cargo run -p rust-mxmlc -- gen ui.mxml -o src/ui_gen.rs --check
```

If you prefer a `build.rs` / `include!(concat!(env!("OUT_DIR"), "/ui_gen.rs"))` workflow,
call the CLI or `rust_mxmlc::generate_from_mxml` yourself and write only under `OUT_DIR`.

## Design rules

- **Single source of truth for component mapping**
  `rustflash_flex::markup::catalog::CATALOG` holds the MXML tag → Flex class mapping and
  `CatalogEntry::codegen_kind()` chooses the typed_ui builder kind. `markup::mxml`,
  `flex-designer` and `rust-mxmlc` all read that catalog; `mxml.rs` only keeps legacy
  aliases for tags outside the designer catalog.
- **IR first**
  `parse_mxml` builds a `DocumentIr` with geometry (`x/y/width/height`, `px` or `%`),
  literals, `{state.x}` bindings, event handlers, `dataProvider` forms, `@Embed(...)`,
  `<mx:XML>`, and `<mx:Rust>` text (`<mx:Script>` is accepted as a legacy alias).
- **Layout priority is explicit**
  - `LayoutStrategy::Pixel` (default): absolute containers (Application/Canvas) preserve
    `x/y/width/height`; percentages become `Length::Percent(...)`. Flow containers still use
    typed_ui's natural layout for their children.
  - `LayoutStrategy::Flow`: container layout wins; child `x/y` inside flow containers is
    ignored, and `width/height="100%"` becomes `Length::Fill`. Canvas children stay absolute.
- **`<mx:Rust>` raw Rust blocks (no ActionScript translation)**
  The script tag contains **Rust source**, not ActionScript, and is included verbatim in
  the generated module:
  ```xml
  <mx:Rust><![CDATA[
  impl State {
      pub fn on_click(&mut self) {
          self.count += 1.0;
      }
  }
  ]]></mx:Rust>
  ```
  - `<mx:Rust>` is the canonical tag; `<mx:Script>` is accepted as an alias and treated
    as raw Rust as well.
  - MXML events are wired into `update()` by matching Rust function names
    (`click="on_click"` → `Message::OnClick`):
    - free function `pub fn on_click(state: &mut State)`;
    - `impl State` method `pub fn on_click(&mut self)`;
    - zero-argument function `pub fn on_click()`;
    - event payloads (`String`, `usize`, `f64`, `Color`) map to the second parameter;
      a state-only handler simply drops the unused payload.
  - `State` fields are still created/upgraded from simple `{state.x}` bindings
    (`dataProvider` bindings become `Vec<String>`), and `state.x` / `self.x` usage in the
    Rust block also adds missing fields and infers `f64` / `bool` / `Vec<String>` /
    `String` when the usage is unambiguous (e.g. `self.count += 1.0`, `!self.enabled`,
    `self.items.push("x".to_string())`).
  - Handlers missing from the Rust block or with an incompatible signature keep a
    `todo!()` arm and a warning instead of breaking code generation.
  - Complex bindings, `@Embed(...)` and `<mx:XML>` emit header warnings and fall back to
    literal defaults.
- **Fine-grained no-diff update mode**
  When every dynamic binding in the document is a simple text/value binding on
  `Label / Button / CheckBox / RadioButton / TextInput / TextArea / Panel /
  TitleWindow / FormItem`, the generator emits a retained `Widgets` handle table
  capturing `NodeId`s once (`program.node_by_key(...)`) and installs a
  `program.set_after_update(...)` hook. The generator analyzes `<mx:Rust>`
  handlers (including local helper call chains) for touched `State` fields and
  emits `message_dirty_mask(&Message) -> u64`. `Widgets::apply` matches that
  mask to direct branches updating only the affected bindings, so state updates
  are pushed to the relevant properties without iterating every binding.
  Unchanged properties are neither allocated nor dirtied, and `view()` /
  reconciliation are skipped entirely.
  Handlers that call unknown external code fall back to an all-fields mask for
  correctness. `typed_ui` validation also consumes only its dirty-node queue:
  when a message touches one leaf, `validate()` does O(1) queue dispatch plus
  layout work for that node instead of scanning all live nodes.
  Documents with unsupported or composite bindings (including `dataProvider`)
  fall back to the standard `Program::new_sized(...)` reconciliation path so no
  dynamic content can be missed.
  `cargo run --release -p rustflash-flex --example typed_ui_bench` compares the
  three update paths on a 3000-node static keyed tree:
  direct diff ~1.42 ms/update vs reactive bindings ~0.0003 ms/update vs
  generated no-diff widgets ~0.0003 ms/update.
- **Data sources**
  `dataProvider` inline arrays and child values are inlined; `DataGrid` `<mx:columns>` /
  `<mx:dataProvider>` rows become typed columns/rows; table-shaped inline arrays degrade to
  a single-column skeleton with a warning.
- **Two-backend parity tests**
  `tests/parity.rs` compares the same MXML through runtime `load_mxml` and the committed
  generated module (`tests/support/generated_parity.rs`): generated file freshness, node
  attributes (class name, position, size, text, selection), and pixel-exact rendered RGBA.
  `tests/generated_compile.rs` additionally compiles generated output for all 50 catalog
  components, data-bearing items/table sources, click/input/select/change/color event
  payloads, and runs embedded `<mx:Rust>` handlers (`events.mxml`, `script.mxml`) to
  verify state updates, helpers, and method/free-function wiring.
