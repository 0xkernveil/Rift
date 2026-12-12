# Rift

A lightweight remote desktop client for macOS. Find a computer, press Return, and work in a native desktop window. Rift keeps your connection library on your Mac.

![Rift showing a library of fictional desktop profiles](docs/library.png)

## Install

[Download Rift for Apple silicon](https://github.com/0xkernveil/Rift/releases/latest) on macOS 14 or later. Open the disk image, drag **Rift** to **Applications**, then eject the disk image.

The app is ad hoc signed and has no Apple notarization. macOS may block the first launch. Verify the download against the release checksum and review [Apple’s guidance for opening downloaded apps](https://support.apple.com/en-us/102445).

## What works

- Search by name, address, account or folder. Star frequently used desktops and revisit recent sessions.
- Recognize desktops by their covers. Each profile keeps one of ten bundled architectural scenes through renames, sorting and restarts.
- Create, edit, duplicate or delete profiles. Open multiple desktops in separate windows.
- Connect directly over RDP with Network Level Authentication (CredSSP/NTLM) and TLS. Choose a desktop size up to 2560 × 1440, resize the window or go full screen.
- Send keyboard, mouse, scroll and Ctrl + Alt + Delete input. Option maps to Alt and Command maps to the Windows key, except for reserved macOS shortcuts.

Rift is an early build. It currently supports a single display per session. The remote resolution stays fixed while the window scales. RD Gateway, Kerberos, clipboard sync, audio and device redirection are outside the current feature set.

## Build and run

Use macOS 14 or later with Xcode Command Line Tools and stable Rust 1.94 or newer. The build uses the macOS SDK and system SQLite.

```sh
./scripts/build-app.sh
open dist/Rift.app
```

To build a drag-and-drop disk image for the host architecture, install `dmgbuild==2.0.0` in an active Python virtual environment and run `./scripts/build-dmg.sh`. The script writes the verified image and a SHA-256 checksum to `dist/`.

## Shortcuts

| Action | Shortcut |
| --- | --- |
| New connection | ⌘ N |
| Search | ⌘ K |
| Edit selection | ⌘ E |
| Import | ⌘ I |
| Connect | Return or double-click |
| Show library | ⌘ 0 |
| Fill the visible screen or restore the library | Double-click the empty top bar |

## Bring your connections

Choose **Import** and review the list before saving. Rift can read a compatible local Devolutions Remote Desktop Manager SQLite library, one or more Microsoft `.rdp` files, or CSV and TSV exports. Only the name, host, port, username, domain and folder are imported. Parent sessions become folder labels for otherwise ungrouped children.

A CSV needs a host column. For example, save this as UTF-8 and choose it in the import dialog.

```csv
Name,Host,Port,Username,Domain,Folder
Atlas Studio,atlas.example.com,3389,designer,STUDIO,Office
```

Rift skips existing profiles with the same name, endpoint, account and folder. It preserves distinct labels for the same host. Rift does not import passwords or decrypt vaults. For a compatible default RDM library, the following command imports directly without a preview while Rift is closed.

```sh
dist/Rift.app/Contents/MacOS/Rift --import-rdm
```

## Privacy and trust

Rift stores profile metadata, favorites and the time of the last successful desktop frame in `~/Library/Application Support/Rift/profiles.json`. This is a local, unencrypted, owner-only file. Treat it as private. The file can also contain a certificate fingerprint and an opaque Keychain reference. Passwords never go into the profile file.

To add a password to an existing profile, select it, press **⌘ E**, enter a username and password, and select **Remember password in Keychain**. You can also opt in when connecting. In that case Rift saves the password after receiving the first desktop frame. Leave the password field empty on subsequent connections to use the saved password. Changing the endpoint or account requires a new password. Choose **More → Forget Saved Password** to remove it.

Rift checks the server certificate before sign-in. If the certificate is untrusted, compare its SHA-256 fingerprint with one obtained from a trusted source. **Trust Once** retries with that certificate for this attempt. **Trust and Remember** pins that certificate to the profile across launches. Cancel if you cannot verify the fingerprint.

If a pinned certificate changes, Rift stops before sign-in. Verify the replacement independently before choosing **More → Forget Trusted Certificate** and reconnecting. Changing the host or port also clears the pin.

## Development

The Rust workspace contains the [session engine](engine/src/lib.rs) built on [IronRDP](https://github.com/Devolutions/IronRDP), [importers](import/src/lib.rs) and [profile store](src/library.rs). The [AppKit interface](native/App.m) uses Objective-C through a small C ABI. Remote frames go directly to a Core Animation layer. Each open desktop has a dedicated worker and a single pending frame slot. With the library alone open, Rift starts no RDP workers, polls no hosts and runs no background sync.

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
./scripts/test-native.sh
```

The native test requires a logged-in macOS desktop. Pass `--keychain` to also create, read and remove a temporary synthetic password.

Set `RIFT_LIBRARY_DIR` to an empty directory when testing a separate library. Use only synthetic profiles in fixtures, screenshots and bug reports.

The tests cover import parsing, duplicate detection, persistence, input encoding, cancellation and TLS negotiation. A local integration run with an IronRDP server also verified NLA, bitmap updates, keyboard and pointer input, and disconnect. Windows host compatibility still needs validation.
