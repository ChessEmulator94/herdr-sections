# herdrc

`herdrc` is an unofficial fork of [Herdr](https://github.com/herdrdev/herdr) 0.9.5
that adds **sections** to the Spaces sidebar. It is a change to Herdr itself, not a
plugin, and is not affiliated with or supported by the Herdr project.

It keeps its own `herdrc` config and state directories, so it runs next to stock
Herdr without sharing or migrating sessions. It does not check for or install
stock Herdr updates.

## Space sections

Sections appear in the expanded sidebar of a single local server. The compact
view, the narrow layout and the combined sidebar for several machines keep
Herdr's stock layout.

| To | Do this |
| --- | --- |
| Create a section | Click `+` next to **Spaces**, or press **Prefix → Alt+G** |
| Move a Space | Drag it onto a heading or between the Spaces of a section, or right-click it and choose **Move to section…** |
| Collapse a section | Click its heading. Spaces and Agents collapse separately |
| Rename, reorder or delete a section | Right-click its heading |

- Agents follow their Space. Linked Git worktrees follow their parent Space.
- A collapsed heading shows how many rows it hides, and the most urgent status
  among them (blocked, then done, then working).
- Deleting a section moves its Spaces to **Ungrouped**. Nothing is closed.
- Sections only organize the sidebar. Files, sessions and the server are untouched.
- Every window of a session shares its sections. A window picks up changes made
  in another one the next time it changes something itself, or when it reattaches.

After you create a Space, a picker asks which section it belongs to and then
offers to name it. Use ↑/↓ or `j`/`k` to move, ←/→ or `h`/`l` to preview a
section's Spaces, and Enter to accept. Escape skips the rest and keeps the
Space. Spaces created from the CLI do not open the picker.

### Shortcuts

Set these under `[keys]` in herdrc's `config.toml`:

| Key | Default | Action |
| --- | --- | --- |
| `new_space_section` | `prefix+alt+g` | Create a section |
| `move_space_to_section` | unset | Move the selected Space to a section |

## Build

Linux and macOS need the Rust toolchain and Zig 0.16.0, like stock Herdr:

```sh
cargo build --release --locked
```

The result is `target/release/herdr`. Install it as `herdrc` to keep it apart
from the stock command.

To build the Windows executable from Linux or WSL, run
`sh scripts/build-herdrc-windows.sh`. It expects the Windows SDK that
`just setup-windows-cross` downloads. `HERDRC_BUILD_DIR` and
`HERDRC_WINDOWS_SDK` override where the toolchain and the SDK live.

## Install on Windows

Stock Herdr 0.9.5 must be installed, because its ConPTY runtime is reused. Then
run in PowerShell:

```powershell
scripts/install-herdrc.ps1 -PatchedBinary <path-to-built-herdr.exe>
```

This adds a `herdrc` launcher to `~/.local/bin` and copies the stock config on
the first install. Stock Herdr is only read, never changed. Start `herdrc` in a
new terminal tab rather than inside stock Herdr. New builds are installed next
to old ones: detach and run `herdrc` again to switch without stopping the server.
