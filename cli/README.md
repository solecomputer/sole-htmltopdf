# sole-htmltopdf

**Dual-mode HTML-to-PDF in Rust: a modern renderer that recognises the
wkhtmltopdf 0.12.6 option grammar.** Built by [Sole Computer](https://sole.computer).

Bring a wkhtmltopdf-shaped local, static-HTML invocation to a maintained Rust
tool, or start fresh with a modern rendering mode. In version 0.0.3,
ordinary page inputs render in order, each starting fresh pages with shared
options and continuous numbering. The `sole-htmltopdf` package gives you the executable and
the `sole_htmltopdf` Rust API under one public name.

This README describes version 0.0.3. Ordered complete-document inputs and
`render_documents` are additions since 0.0.1; the examples below target 0.0.3.

Requires Rust 1.93 or newer.

## Get started

```sh
cargo install sole-htmltopdf --version 0.0.3
sole-htmltopdf input.html output.pdf
cat input.html | sole-htmltopdf - - > output.pdf
sole-htmltopdf --strict --stylesheet print.css input.html output.pdf
```

The modern mode is the default. Add `--quirks` when you want the wkhtmltopdf
0.12.6 rendering profile:

```sh
sole-htmltopdf --quirks invoice.html invoice.pdf
```

Input and output can each be a path or `-` for a pipeline. Use `--stylesheet`
to add author CSS, `--asset-root` to grant a document access to one local
resource tree, and `--strict` to make unsupported requests, incomplete mode
bundles, and render warnings fail the job. The command line
recognises wkhtmltopdf 0.12.6's documented option grammar; `--extended-help`
states each option's disposition. In single-input jobs, CLI header/footer
desugaring notices are printed but are not collected by `--strict`; independent
engine warnings can still refuse that job. The multiple-input path collects
all those CLI notices, including face/size substitutions, before writing.

In version 0.0.2, `--disable-external-links` omits clickable URI
annotations while keeping the document's visible content. `--enable-external-links`
permits validated absolute HTTP(S)/mailto body links in modern mode and under
`--quirks`. The last of the pair wins; quiet hides its translation notice.
Disabling annotations keeps link validation and warnings, so strict mode can
still refuse unusable links. Internal links and network access are unchanged.
The Rust equivalent is `RenderOptions.external_links = ExternalLinks::Disabled`;
the default is Enabled. These additions are not in version 0.0.1.

## Use it from Rust

```toml
[dependencies]
sole-htmltopdf = "0.0.3"
```

```rust
use sole_htmltopdf::{render, InputRef, RenderHost, RenderOptions};
```

The library re-exports the separately packaged `sole-htmltopdf-engine`, so the
CLI and embedded use share the same renderer and types. `render` joins its
input fragments into one document. The `render_documents` entry
prepares independent documents in one bounded job and returns the same PDF
plus structured warnings.

`sole-htmltopdf` is designed for bounded, local, static documents. Rendering is
offline: it fetches no network resources and runs no JavaScript.
Document-discovered local resources are denied by default. --asset-root grants
one confined tree; --enable-local-file-access grants each file's named parent
when no asset root is set. Multiple-input body symlinks must also satisfy the
primary-source confinement described by --help.

Licensed under either MIT or Apache-2.0, at your option. See `LICENSE-MIT`,
`LICENSE-APACHE`, and `THIRD-PARTY-NOTICES.md`.
