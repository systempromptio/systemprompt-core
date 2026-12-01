# 08. Platforms and packaging

Target: Windows, macOS and Linux, each with a desktop window. Linux comes first, headless, because the engine and the proxy need no window and a Linux `run` and `serve` are what servers and the `agent-runs` adapter need.

## 1. Starting points

| | Bridge | Harness |
|---|---|---|
| Windows | Ships; window; policy hive; DACLs | Builds and packs; never launched |
| macOS | Ships; window; managed preferences; Keychain | Type-checks and tests only |
| Linux | Ships headless (`proxy`); no window | Not built |
| Keyrings | Windows native, Apple Keychain, Secret Service and keyutils | Windows only |
| Platform code style | Real implementations per system | `cfg(windows)` with a stub beside it (50 sites) |
| Window toolkit (amended 2026-11-29) | Web view | `gpui-kit` `=0.9.1`, replaced by Rune at one pinned commit in front-end F0 to F3 ([`../../frontend/`](../../frontend/README.md)) |

The bridge is ahead on every row except the window toolkit. Its platform code is the base; the harness's Windows-only code is checked against it and deleted where it duplicates.

## 2. One platform contract

Stubs are replaced by a `platform` module per concern with one trait and three real implementations, so a missing implementation is a compile error on that target. `cfg(target_os)` appears only inside `platform` modules (a gate enforces it).

| Concern | Windows | macOS | Linux | Owner |
|---|---|---|---|---|
| Secret sealing | DPAPI, Credential Manager | Keychain | Secret Service, keyutils; with no keyring, sign-in is memory only | `device` |
| Owner-only files | DACLs | `0600`, `O_NOFOLLOW` | Same | `device` |
| Base directories | `%LOCALAPPDATA%`, `%ProgramData%` | `~/Library/Application Support` | XDG | `device` |
| Machine policy | `HKLM\SOFTWARE\Policies\…`, SYSTEM policy-writer task | Managed preferences profile (user withdraws it by hand) | Files under `/etc` | `machine` |
| Scheduler | Task Scheduler | launchd | systemd user units | `machine` |
| Elevation | UAC | Authorization prompt | `pkexec` or documented manual step | `machine` |
| Single instance | Named pipe | Unix socket in the data root | Same | `device` |
| Deep links | Registry scheme | `Info.plist` URL types | `.desktop` `x-scheme-handler` | extension `shell` |
| Shell for the tool | PowerShell 7, Git Bash, Windows PowerShell, cmd | `zsh`, `bash`, `sh` | `bash`, `sh` | `engine` |
| Output decoding | Console code pages | UTF-8 | Locale charset | `engine` |
| Child-tree kill | Job objects | Process groups | Process groups, `PR_SET_PDEATHSIG` | `engine` |
| Window, tray, notifications | Toolkit; tray | Toolkit; menu-bar item | Toolkit on Wayland and X11, required (**to verify**; if the pinned version does not support it, the pin is raised or patched); tray where the desktop has one | extension `shell` |
| Toolkit (amended 2026-11-29) | Rune | Rune | Rune on Wayland and X11; hello window launched on all three in front-end F0 | `extensions/ui/hosts/desktop` |

Each product must carry its own identity across all of these: app id, URL scheme, data root, task names. They come from `BrandDecl`, so two brands and several channels install side by side.

## 3. Packaging

Owned by the extension. Core produces no artefact.

| Target | Artefact | Signing | Channels |
|---|---|---|---|
| Windows x64 (arm64 later) | Per-user NSIS installer; an administrator MSI or `install --apply` path for MDM | Authenticode | Scoop, direct download, MDM |
| macOS universal | `.app` in a `.dmg`; `.pkg` for MDM | Developer ID, notarization | Homebrew tap, direct download, MDM |
| Linux x64, arm64 | Static headless binary; AppImage, `.deb`, `.rpm` for desktop | Detached signature | Existing APT and RPM repositories |

- `release-sign.yml` (CycloneDX SBOMs, provenance attestation, cosign keyless, GitHub release) moves from core to the template. The reference builds are signed with the identities the bridge release uses today; installs copy the workflow and sign their own brand with their own identity. Core never signs a fork.
- Packaging scripts read identity from `<binary> package --describe` (JSON from `BrandDecl`). The brand table exists once; today the harness writes it twice.
- Homebrew and Scoop manifests are generated in the release job, ending the manual drift.
- Nothing ships unsigned once an external user exists.

## 4. Update

The bridge's `update/` moves to core's `update` slice, the device-infra crate `systemprompt-update` (`crates/infra/update`). It depends only on the shared layer, so the bridge and the harness link it without linking each other. The fail-closed policy stays with the product: when the bridge's last-sync sentinel is unreadable, corrupt or from another gateway, automatic staging is withheld and a start-up fault is recorded. The feed and signing identity belong to the product, declared in `BrandDecl`. This brings auto-update into scope for the harness earlier than its own plan assumed, because the bridge's fleet already relies on it.

What the slice holds:

- **Target.** `UpdateTarget` names the product, its running version and platform slug, the instance URL, an optional release channel, the directory downloads are staged in, the binary name and the `InstallStrategy`. The bridge asks `/v1/bridge/latest` and `/v1/bridge/download/{platform}`; the harness asks `/v1/harness/latest` and `/v1/harness/download/{platform}`, each with `channel` when one is set.
- **Authentication.** The caller passes its own `reqwest::Client` and a `FeedAuth` that adds its credentials to each request: the bridge its gateway bearer, the harness its instance session token.
- **Check.** The manifest is compared by semver precedence into `Current`, `Available` or `Staged`. The bridge adds its release-window admission on top.
- **Download.** The artifact streams to a temporary file, hashed as it arrives, with a progress callback that can forward to a channel and a cancel flag read on every chunk. It takes its final name only when the byte count and SHA-256 both match the manifest; a cancel, a short or long body or a digest mismatch removes it. Superseded downloads are pruned.
- **Install.** `SwapBinary` renames the running image aside and the new binary into its place (Windows bridge). `AppBundle` replaces the macOS `.app` after `codesign` and Gatekeeper accept it. `Tarball` unpacks the Linux archive and renames the binary over the running one. `RunInstaller` is the harness on Windows: the verified NSIS setup starts with `/S /UPDATE=1 /RELAUNCH=1` and the caller quits; the installer waits for the process to exit, replaces the files and starts the new build. Every other install returns `AfterInstall::Relaunch`, and `relaunch` starts the new build before the caller quits.
- **Feed.** The gateway serves both feeds from one implementation over a product: `gateway.bridge_releases` for the bridge, `gateway.harness_releases` for the harness (the same shape, `harness-v` tags by default, optional named channels that set their own tag prefix or pinned version). Each answer carries the release's Markdown body as `notes`, cut to 16 KiB. The harness authenticates with the instance session token it already sends to the manifest; no harness platform is served anonymously. Section 1.5 of `10-release-and-fleet-handover.md` has the routes and an example. Written, not yet compiled or tested.
- **Trust.** Until signing identities are provided, a harness update is trusted as the authenticated instance's feed plus the size and SHA-256 it advertises. Signing the harness and checking that signature before install is an owner decision, not yet made.
- **Phase.** `UpdatePhase` carries every phase a user interface shows: unknown, disabled, checking, up to date, available (with the release notes), downloading, installing, ready to restart and failed. `ReleaseManifest.notes` holds the release's Markdown notes for a What's New view; an older feed without it still parses.

## 5. Build matrix after the change

| Where | Runner | Runs |
|---|---|---|
| Core push run | `ubuntu-latest` | All gates; device crate tests; headless compositions built and booted against the mock instance |
| Core push run, scoped | `windows-latest`, `macos-latest` | `platform` modules and native device tests, only when a device crate changed |
| Template push run | all three | Check, test, release build, package, smoke test to the sign-in gate |
| Template and install release | all three | Sign and publish |

Core's native work shrinks from today's full `bridge-native` matrix on every push to a scoped check. The window toolkit is compiled only in the template and in installs.

## 6. Manual verification that no CI replaces

Before the fleet handover, on real machines: Windows 10 and 11 (standard user and administrator, with and without an MDM-pinned key), macOS (Apple silicon and Intel), one Linux desktop on Wayland and one on X11. The walk is the harness handover's first-run list plus the bridge's: sign-in by loopback and by paste code; sealed sign-in surviving a restart; sync; a governed call on each protocol; a denied tool; each shell with a non-UTF-8 code page; background job killed with its tree; snapshot revert; Drive sync; each managed host configured, repaired after drift and removed; the policy writer applying a change without a prompt; uninstall leaving only foreign entries.
