# Terraform Plan Viewer

A small desktop app that turns the long text output of `terraform plan` into an
overview: how many resources each **module** and each **resource family**
(for example `aws_lambda_function`) will create, update, destroy, replace or read,
with the change details of each resource below.

![Terraform Plan Viewer](shots/now.png)

## Download

Get the latest build for your system from the
[Releases page](https://github.com/tecracer/terraform-plan-viewer/releases):

| System  | File                                         |
|---------|----------------------------------------------|
| macOS   | `plan-viewer-<version>-macos-universal.zip` (Apple Silicon and Intel) |
| Windows | `plan-viewer-<version>-windows-x64.zip`      |
| Linux   | `plan-viewer-<version>-linux-x64.tar.gz`     |

The builds are not signed. On macOS, if the app is blocked the first time, right-click
**Plan Viewer.app** and choose **Open**, or run
`xattr -dr com.apple.quarantine "Plan Viewer.app"`. On Windows, choose
**More info → Run anyway** if SmartScreen asks.

## Use

1. Run `terraform plan` (with or without `-no-color`) and copy its output,
   or save it: `terraform plan -no-color > plan.txt`.
2. Open Plan Viewer and click **Paste plan**, click **Open plan…**, drop the file
   on the window, or start it with the file: `plan-viewer plan.txt`.
3. Pick a module, a resource family or an action on the left; click a resource to
   see its details. Turn on **only changed lines** to hide unchanged attributes.

The status bar tells you whether the counts match terraform's own
`Plan: X to add, Y to change, Z to destroy.` line.

## Build from source

Needs a recent stable [Rust](https://rustup.rs/).

```sh
cargo build --release
./target/release/plan-viewer            # opens with a built-in example plan
./target/release/plan-viewer plan.txt   # opens a saved plan
```

### Install on macOS from source

```sh
./install-macos.sh               # builds, installs "Plan Viewer.app" into /Applications
                                 # and the `plan-viewer` command into ~/.local/bin
./install-macos.sh --uninstall   # removes both again
```

Set `APP_DIR` or `BIN_DIR` to install somewhere else
(for example `BIN_DIR=/usr/local/bin ./install-macos.sh`).

On Linux you also need the usual window-system libraries
(for example on Ubuntu: `libxkbcommon-dev libgl1-mesa-dev libx11-dev libxcursor-dev
libxrandr-dev libxi-dev libwayland-dev libgtk-3-dev`).

## Releasing

1. Add the changes under a new version heading in [CHANGELOG.md](CHANGELOG.md) and
   set the same `version` in `Cargo.toml`.
2. Commit, then tag and push: `git tag v0.2.0 && git push origin main v0.2.0`.
3. The **Release** workflow builds macOS, Windows and Linux and publishes them as a
   GitHub release with the changelog section as release notes.

## License

MIT, see [LICENSE](LICENSE).
