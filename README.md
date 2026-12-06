<div align="center">
  <img src="static/favicon.png" alt="Lumora logo" width="72">
  <h1>Lumora</h1>
  <p><strong>Batch edit in Lightroom Classic using a style learned from your own photos.</strong></p>
  <p><a href="https://github.com/SnootyPascal/Lumora/releases/download/v0.1.0/Lumora-0.1.0-macOS-arm64.zip"><strong>Download for Mac · Apple silicon</strong></a> · <a href="https://github.com/SnootyPascal/Lumora/releases">Releases</a> · <a href="#quick-start">Quick start</a></p>
</div>

![Lumora's photo library with filters and a selection ready for editing](docs/images/lumora-library.jpg)

*Lumora’s photo library shown with a demo catalog.*

## What it does

Lumora learns how you adjust exposure, white balance, and tone from a Lightroom Classic catalog you’ve already edited. It predicts individual settings for new photos and sends them to Lightroom Classic as editable Develop adjustments. Training and photo analysis run locally on your Mac.

| Workspace | What you can do |
| --- | --- |
| **Style models** | Train on a finished shoot or import a compatible version 1 style model. |
| **Library** | Filter by Lightroom flags, stars, color labels, and folders. Include or skip previously edited photos. |
| **Atelier** | Choose a color look and its strength. Optionally add Lightroom masks for areas such as skin, the subject, or the sky. |
| **Send to Lightroom** | Compare a preview, edit a sample batch, then process the rest. You can also opt in to replacing previous Lumora edits. |

**Example.** Train on a wedding you’ve finished. For the next wedding, select your picks and run a test batch with both outdoor portraits and reception photos. Check their individual exposure and color adjustments in Lightroom before applying the style to the full selection.

## Quick start

1. Download the [macOS pre-release](https://github.com/SnootyPascal/Lumora/releases/tag/v0.1.0), unzip it, and move Lumora.app to Applications.
2. Open **Lightroom** in Lumora and choose **Install plugin**. Restart Lightroom Classic and wait for **Connected**.
3. Train a model under **Style models** or import an existing one.
4. Select photos in **Library** and open **Atelier → Send to Lightroom**.

The public pre-release is for Apple silicon Macs and requires Adobe Lightroom Classic. The build is ad hoc signed and has not been notarized by Apple.

## Build from source

On Apple silicon, install Xcode Command Line Tools, Rust, and Bun.

```sh
bun install --frozen-lockfile
bun run check
cargo test --locked --manifest-path src-tauri/Cargo.toml
bun run tauri build --target aarch64-apple-darwin --bundles app
```

Use `bun run tauri dev` for development. The packaged app is built under `src-tauri/target/aarch64-apple-darwin/release/bundle/macos/`.

[Changelog](CHANGELOG.md) · [MIT license](LICENSE) · [Report an issue](https://github.com/SnootyPascal/Lumora/issues)
