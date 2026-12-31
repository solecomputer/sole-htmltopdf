# sole-htmltopdf-engine

**A dual-mode HTML-to-PDF engine in Rust, with a modern renderer and a
wkhtmltopdf 0.12.6 compatibility profile.** Built by
[Sole Computer](https://sole.computer).

Embed the same renderer that powers `sole-htmltopdf` while keeping control of
input, resources, and output in your own host. Modern rendering is the default;
select `RenderMode::Wkhtmltopdf0126(Bundle::wkhtmltopdf_0_12_6())` for the
compatibility profile.

This README describes version 0.0.7. The additive `render_documents` route was
introduced after 0.0.1; the dependency example below targets 0.0.7.

```toml
[dependencies]
sole-htmltopdf-engine = "0.0.7"
```

```rust
use sole_htmltopdf_engine::{render, InputRef, RenderHost, RenderOptions};
```

Supply an `InputRef`, a `RenderHost`, and `RenderOptions`; `render` returns PDF
bytes together with structured warnings. `render` joins fragments into one
document; the `render_documents` entry prepares independent ordered
documents under one job envelope, retaining local styles and resource contexts.
Applications that want the ready-made
command line and the shorter `sole_htmltopdf` import can depend on
`sole-htmltopdf` instead.

In version 0.0.2, `RenderOptions.external_links` selects
`ExternalLinks::Enabled` (default) or `Disabled` for both render entrances.
Disabled omits URI annotations while preserving visible content and encountered
link-refusal diagnostics. Enabled permits validated absolute HTTP(S)/mailto body
links in both modern and legacy profiles. This is output policy,
not a validation waiver or a network permission, and is not in version 0.0.1.

The engine is designed for bounded, local, static documents. The engine owns no
filesystem, network, clock, or environment access. Filesystem resources are
resolved through the supplied RenderHost; inline inputs, inline styles and data:
resources are supplied directly. It does not execute JavaScript.

Licensed under either MIT or Apache-2.0, at your option. See `LICENSE-MIT`,
`LICENSE-APACHE`, and `THIRD-PARTY-NOTICES.md`.

## Nesting in WebAssembly

In release builds for wasm32, the maximum DOM depth is 128 in both
rendering modes. The count includes implied elements and text nodes.
You can lower this limit with `RenderOptions::max_depth`. Higher settings
still use 128 on wasm32. Deeper documents return `Error::DocumentTooComplex`
with the nesting depth diagnostic. Native builds still default to 512.
