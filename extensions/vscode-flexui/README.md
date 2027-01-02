# RustFlash FlexUI Designer (VS Code extension)

Visual MXML editor for FlexUI / FlexLib / MX components, powered by the
RustFlash FlexUI designer WebAssembly renderer.

## Features

- Opens `.mxml` files in a visual designer by default (WinForms-like designer surface).
- Toolbox with 117 FlexLib + MX components, collapsible toolbox groups, drag/drop,
  nested container layouts (Canvas / VBox / HBox / Panel / Form / Tile / ViewStack /
  FlowBox / WindowShade and more — drop components into containers, with an indented
  document outline tree), selection handles, property panel, generated MXML tab, and generated **Rust** tab
  (`rust-mxmlc` typed_ui skeleton with Copy Rust button; `<mx:Rust>` blocks are embedded
  verbatim and matching event handlers are wired automatically).
- Edits synchronize with the backing VS Code text document:
  - Visual changes update the document (and mark it dirty).
  - Manual edits in the text editor update the visual designer.
  - `Ctrl+S` / the Save button saves the MXML file.
- Commands:
  - **RustFlash: Open in FlexUI Visual Designer**
  - **RustFlash: Open MXML as Text**
- Available from the Explorer context menu, editor title menu, and Command Palette.

## Demo

Open [`test/Demo.mxml`](test/Demo.mxml) in the Extension Development Host to see
the designer rendering a button, a FlexLib `CanvasButton` and a label.

## Development

The extension media is generated from the repository's web designer:

```bash
node extensions/vscode-flexui/scripts/build-media.mjs
```

Run extension tests:

```bash
node --test extensions/vscode-flexui/test/*.test.js
```

To try it in VS Code, open this repository and run an Extension Development Host
with this folder as the extension (`code --extensionDevelopmentPath=extensions/vscode-flexui`).
