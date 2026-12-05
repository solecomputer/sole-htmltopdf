# sole-htmltopdf

`sole-htmltopdf` is a serious Rust successor to wkhtmltopdf: a real attempt to
replace a long-used project abandoned upstream, not merely wrap it or preserve
it in amber. It already turns bounded, local, static HTML into PDF, recognises
wkhtmltopdf 0.12.6's documented option grammar, and pairs that migration path
with a modern rendering mode built to keep growing toward today's document
needs. It is not yet a drop-in replacement.

**Dual-mode HTML-to-PDF in Rust: a modern renderer that recognises the
wkhtmltopdf 0.12.6 option grammar.** Built by [Sole Computer](https://sole.computer).

Bring a wkhtmltopdf-shaped local, static-HTML invocation to a maintained Rust
tool, or start fresh with a modern rendering mode. In version 0.0.2,
ordinary page inputs render in order, each starting fresh pages with shared
options and continuous numbering. Unsupported requests and skipped bodies or
covers are reported. The `sole-htmltopdf` package gives you the executable and
the `sole_htmltopdf` Rust API under one public name.

This README describes version 0.0.2. Ordered complete-document inputs and
`render_documents` are additions since 0.0.1; the examples below target 0.0.2.

Requires Rust 1.93 or newer.

What 0.0.2 does not draw, and reports on standard error:
- backgrounds, borders and table geometry inside a header or footer band;
  images inside a band are replaced by their alt text;
- list markers (bullets and numbering);
- the text of a header or footer band taller or wider than its margin box: that
  band is not drawn at that margin, and the warning says so; a larger top or
  bottom margin shows a band too tall, and a wider page or narrower side margins
  show one too wide;
- the presentation of `<s>`, `<strike>`, `<del>`, `<u>`, `<ins>`, `<sup>`,
  `<sub>`, `<q>`, `<pre>`, `<mark>`, `<small>`, `<center>` and similar
  elements, which the warning names; form controls and embedded content
  (`<input>`, `<select>`, `<svg>`, `<iframe>` and the like), also named;
- the HTML attributes `color`, `size`, `face`, `noshade` and the layout
  attributes already named in the warning;
- a stylesheet declaration this version draws differently, such as a dashed
  border drawn solid.

`--strict` refuses a job with any of these. Hidden content (`hidden`,
`dialog` without `open`, `datalist`) is not drawn, and a horizontal rule is.

An output path may be a regular file, a file that does not exist yet, a
symbolic link to a regular file, or the null device named directly. A named
pipe, a directory, another device, a link to the null device, or a descriptor
name such as `/dev/stdout` is refused; write to standard output with `-`. A
descriptor name that reaches a pipe this program holds open for writing alone, such
as `/dev/fd/3`, is written to; a pipe it also holds for reading, or holds for
reading only, is refused. A pipe held for writing whose reader has already gone
makes the program wait for a reader rather than fail.

## Get started

```sh
cargo install sole-htmltopdf --version 0.0.2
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
bundles, and render warnings fail the job. Separate covers, TOC and per-object
options remain unsupported. The command line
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
sole-htmltopdf = "0.0.2"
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
