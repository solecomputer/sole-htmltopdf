# sole-htmltopdf

**You shouldn't need a web browser to print a document.**

`sole-htmltopdf` turns HTML and CSS into PDF in pure Rust. Use it as a
command or build it into your application. It also aims to become a drop-in
replacement for wkhtmltopdf, the popular and now abandoned converter, emulating all its quirks.

Raison d'etre: Think of an invoice. Your application already knows every item, every price
and exactly how the page should look. Why ship a browser to print it?
Why send a customer's details to someone else's server? With
`sole-htmltopdf`, the application can make the PDF right where it made
the invoice. Even offline.

We want that freedom everywhere software runs. You can
build the renderer in a single executable for a server
or a tiny container. A desktop app can call the Rust library directly.
You can compile to WebAssembly and execute it in a browser. No Chromium, no Qt, no C libraries.

## Make your first PDF

From this checkout, with Rust 1.93 or newer:

```sh
cargo install --path cli
echo '<!doctype html><h1>Invoice 102</h1><p>Total due: $48.00</p>' > invoice.html
sole-htmltopdf invoice.html invoice.pdf
```

Open `invoice.pdf`. Or use the command in a pipeline:

```sh
sole-htmltopdf - - < invoice.html > copy.pdf
```

## Two modes

**Modern** is built for the HTML of today. You write modern HTML and CSS, and you get the PDF you expect from a modern generator. That is the standard it is made to meet, and its support for the modern web grows with every version.

**Emulation** is made to be a drop-in replacement for wkhtmltopdf 0.12.6. Put it in your code where wkhtmltopdf was. It takes the familiar command-line options, reproduces smart shrinking and gives you similar output. From that moment you have a static, portable Rust library instead of an abandoned program, and you can move to modern mode whenever you want.

```sh
sole-htmltopdf --emulation invoice.html invoice.pdf
```

Run `sole-htmltopdf --extended-help` for the option-by-option guide.

## Put it inside your application

The `sole-htmltopdf` package gives you the command and the
`sole_htmltopdf` Rust library. Use `render` for one document or
`render_documents` to combine several. Your application controls access to
fonts, stylesheets and images through `RenderHost` and gets PDF bytes back.

Built by [Sole Computer](https://sole.computer). Open source under
MIT or Apache-2.0, at your option.
