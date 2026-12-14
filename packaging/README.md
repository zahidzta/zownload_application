# Zownload CLI Packaging & Releases

## Creating a CLI Release

1. Ensure `crates/Cargo.toml` (`[workspace.package].version`) and `packaging/npm/zownload/package.json` match version `X.Y.Z`.
2. Push tag `cli-vX.Y.Z` (or run `.github/workflows/cli-release.yml` manually via **Actions -> CLI release packages**).
3. The workflow builds:
   - `zownload-cli-windows-x64.zip`
   - `zownload-cli-linux-x64.tar.gz`
   - `zownload-cli-macos-x64.tar.gz`
   - `zownload-cli-macos-arm64.tar.gz`
   - `zownload-engine-windows-x64.zip`
   - `zownload-engine-linux-x64.zip`
   - `zownload-engine-macos-x64.zip`
   - `zownload-engine-macos-arm64.zip`
   - `SHA256SUMS`
4. It also generates ready-to-publish manifests in the `cli-package-manifests` workflow artifact:
   - `homebrew/Formula/zownload.rb`
   - `winget/manifests/z/zahidzta/ZownloadCLI/<version>/*.yaml`
   - `npm/` (`@zahidzta/zownload` + `@zahidzta/zownload-*` platform packages)
5. Review and publish the draft GitHub Release created by the workflow before submitting/publishing to package managers.

## Publishing to Package Managers

- **Winget:** Copy `winget/manifests/z/zahidzta/ZownloadCLI/<version>/` from `cli-package-manifests` into a fork of `microsoft/winget-pkgs` (`manifests/z/zahidzta/ZownloadCLI/<version>/`) and open a PR (validate locally with `winget validate --manifest ...`).
- **Homebrew:** Copy `homebrew/Formula/zownload.rb` into your tap repository `zahidzta/homebrew-zownload` under `Formula/zownload.rb`. Users install with:
  ```sh
  brew tap zahidzta/zownload
  brew install zownload
  ```
- **npm:** Publish the four platform packages first, then the wrapper package (`npm publish --access public` inside each directory under `npm/`):
  ```sh
  for pkg in @zahidzta/zownload-win32-x64 @zahidzta/zownload-darwin-arm64 @zahidzta/zownload-darwin-x64 @zahidzta/zownload-linux-x64 zownload; do
    npm publish "./npm/$pkg" --access public
  done
  ```
  Users install with `npm install -g @zahidzta/zownload` (or run `npx @zahidzta/zownload`).
