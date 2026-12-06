# Lumora

Lumora is a local photo editing assistant for Adobe Lightroom Classic. It learns from photos you have edited and applies exposure, white balance, tone, and optional looks and masks to new photos.

## Download

Download [Lumora for macOS on Apple silicon](https://github.com/SnootyPascal/Lumora/releases/download/v0.1.0/Lumora-0.1.0-macOS-arm64.zip) or browse [all releases](https://github.com/SnootyPascal/Lumora/releases). The first public build is ad hoc signed and has not been notarized by Apple.

1. Unzip the download, move Lumora.app to Applications, and open it.
2. In Lumora, open **Lightroom** and choose **Install plugin**. Restart Lightroom Classic.
3. Open **Style models** to train from an edited Lightroom catalog or import an existing version 1 model.
4. Select photos in **Library**, then use **Atelier → Send to Lightroom**. Try a sample batch first to review the result.

## Build from source

On Apple silicon, install Xcode Command Line Tools, Rust, and Bun.

```sh
bun install --frozen-lockfile
bun run check
cargo test --locked --manifest-path src-tauri/Cargo.toml
bun run tauri build --target aarch64-apple-darwin --bundles app
```

Run `bun run tauri dev` for development. The packaged app is built under `src-tauri/target/aarch64-apple-darwin/release/bundle/macos/`.

See the [changelog](CHANGELOG.md) and [MIT license](LICENSE). The project includes MIT-licensed code from Joe Malott.
