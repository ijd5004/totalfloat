# Releasing

Releases are built in `ijd5004/totalfloat` by `.github/workflows/release.yml` when a version tag is pushed. Forks don't run the workflow.

## Publishing a release

1. Merge everything the release needs, including the `version` bump in the root `Cargo.toml` and in `plugins/totalfloat/plugin.json`, and its `CHANGELOG.md` entry, and confirm `just check` passes on `main`. A test fails while the plugin's version differs from the workspace's. Codex and Antigravity install the plugin from git, so it has no release file.
2. Tag `vX.Y.Z` on `main` and push the tag. Wait for the release workflow.
3. Replace the generated release notes with the version's `CHANGELOG.md` section (`gh release edit vX.Y.Z --notes-file`).

Pushing a tag such as `v0.1.0` runs `.github/workflows/release.yml`. It builds the web app and a Linux and a Windows binary with it compiled in, unpacks each archive and runs it (version, `inspect`, `schedule`, `new`, an MCP handshake, and `serve` showing the app), writes a CycloneDX SBOM for each target and `SHA256SUMS`, and publishes a GitHub release. On Windows the test also fails if the exe needs the Visual C++ Redistributable. Releases are Linux (x86-64) and Windows (x86-64, a `.zip` with the files at its root, so Explorer's **Extract All** gives one folder). A macOS build passed the same test, and the workflow says how to add it back. A tag with a hyphen, such as `v0.1.0-rc.1`, publishes a pre-release.

The Windows job also packs the exe into `totalfloat-vX.Y.Z-x86_64-pc-windows-msvc.mcpb`, an extension that Claude Desktop installs when someone opens the file. `cargo xtask extension pack` builds it from `install/claude-desktop/` and gives it the workspace's version. `cargo xtask extension check` then unpacks it, starts the command its manifest names, and fails the release if the program doesn't answer or reports another version. To check the manifest against the format's schema after changing it, unpack the file and run `npx @anthropic-ai/mcpb validate` on its `manifest.json`.

Each archive is published twice: under its versioned name, such as `totalfloat-v0.1.0-x86_64-unknown-linux-gnu.tar.gz`, and as a byte-identical copy without the version, `totalfloat-x86_64-unknown-linux-gnu.tar.gz` and `totalfloat-x86_64-pc-windows-msvc.zip`. The extension is published twice in the same way. `SHA256SUMS` lists both, and both are attested. The docs site's download buttons link to the version-free copies through `releases/latest/download/<name>`, which always serves the latest release. The install scripts download the versioned files. The `Install scripts` workflow (`.github/workflows/install.yml`) checks weekly, and on pull requests that change the release workflow, that the latest release has all three version-free copies.

The binary reports the version in the root `Cargo.toml`. For a pre-release tag such as `v0.1.0-rc.1`, the smoke test expects `0.1.0`.

## Attestations

In a public repository, the workflow attests build provenance for every file. It also attests both names of the Linux tarball and Windows zip against their respective CycloneDX SBOMs. In a private repository, the workflow skips both kinds of attestation.

Each SBOM describes the CLI's Rust dependencies for one target. Replace `.tar.gz` or `.zip` on the versioned archive name with `.cdx.json` to find it. The original `totalfloat-vX.Y.Z.cdx.json` download remains a copy of the Linux SBOM.

To verify build provenance for a download, run

```sh
gh attestation verify totalfloat-x86_64-unknown-linux-gnu.tar.gz --repo ijd5004/totalfloat
```

To verify the SBOM attestations for both archives and the Claude Desktop extension, run

```sh
gh attestation verify totalfloat-x86_64-unknown-linux-gnu.tar.gz --repo ijd5004/totalfloat --predicate-type https://cyclonedx.org/bom
gh attestation verify totalfloat-x86_64-pc-windows-msvc.zip --repo ijd5004/totalfloat --predicate-type https://cyclonedx.org/bom
gh attestation verify totalfloat-x86_64-pc-windows-msvc.mcpb --repo ijd5004/totalfloat --predicate-type https://cyclonedx.org/bom
```

The extension bundles the same `totalfloat.exe` as the zip, so both carry the Windows SBOM.

## Checking a download

```sh
sha256sum --check --ignore-missing SHA256SUMS
```

On Windows, see [the install guide](guide/install.md#windows).

## Practice run

Choose an unused pre-release tag that matches the workspace version. For example, use `v0.5.1-pr.41` when the root `Cargo.toml` says `0.5.1`. Pushing the tag publishes a pre-release.

Download the artifacts from that pre-release and verify both names of each archive and of the extension with the commands above. Copies with the same bytes share a digest, so check that the verified subject list names each file. After checking the results, delete the practice release and its remote tag. Substitute the tag you used.

```sh
gh release delete v0.5.1-pr.41 --yes --cleanup-tag
```
