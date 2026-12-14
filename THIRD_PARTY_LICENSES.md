# Third-party notices

`w2a` relies on third-party software through Cargo and external Android tooling.

## Rust dependencies

The dependency graph is resolved by `Cargo.lock`. Direct dependencies include serde, serde_json, thiserror, clap, sha2 and crossterm in fixtures. Their licenses are recorded in the Cargo package metadata and remain subject to their respective authors' notices.

The project does not copy third-party source code into the repository except for the small runtime/template code under the project license. Contributors must update this file when vendoring code or adding a component whose license is not already represented by Cargo metadata.

## Android SDK and NDK

The Android SDK command-line tools, platform, Build-Tools, emulator and NDK are downloaded by the setup script from Google's distribution endpoints. They are not redistributed by this repository. Their own license agreements apply on the machine where they are installed.

## JDK, Go and Rust toolchains

The JDK, Go toolchain and Rust toolchain are external prerequisites. Each installation remains under its own license and is not bundled in the source distribution.

## Generated artifacts

APK files, debug keystores, emulator screenshots and build logs are local build outputs. Do not commit release keystores, passwords, generated APKs or private source reports.
