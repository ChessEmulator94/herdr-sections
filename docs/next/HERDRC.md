# herdrc: local Windows build

`herdrc` is a local patch to Herdr 0.9.5, not a workflow plugin. It uses
the `herdrc` app directory and a separate named session; it does not migrate or
attach to the stock session. On Windows the launcher reads the active build
from `%LOCALAPPDATA%\herdrc\bin\current.txt`.
Run `scripts/install-herdrc.ps1 -PatchedBinary <path-to-built-herdr.exe>` in
PowerShell to copy those files and install the launcher in `~/.local/bin`.
The installer only reads the stock install and config. It seeds the patched
config on first install without copying any session data. Launch `herdrc` in
a new terminal tab to avoid nesting it inside the stock multiplexer.
Run `herdr` in a separate tab to return to the stock session. Running `herdrc`
again reattaches to the patched session.

On the machine where this patch was built, run `sh scripts/build-herdrc-windows.sh`
in WSL to rebuild with the isolated toolchain. The Windows executable is written
to `~/.local/herdrc-build/target/x86_64-pc-windows-msvc/release/herdr.exe` in WSL.

## Space sections

In the expanded local sidebar, click `+` next to **Spaces** or press
**Prefix → Alt+G**. Enter a section name, or press Escape to cancel. To change
the shortcut, set `new_space_section` under `[keys]` in
`%APPDATA%\herdrc\config.toml`.

Drag a Space onto a section heading to move it there or onto **Ungrouped** to
move it out. Named headings expand and collapse independently in Spaces and
Agents. Agents follow their Space automatically. Git worktree children follow
their parent Space. Sections organize the sidebar only, not files or sessions.
Right-click a named heading to rename or delete it. Deleting moves its Spaces
to **Ungrouped** without closing them. **Ungrouped** can collapse too.

After creating a Space from the TUI, the centered picker offers existing
sections, **Create a section…**, and **Leave ungrouped**. Use ↑/↓ or `j`/`k`
to move, and ←/→ or `h`/`l` to collapse or preview each section's Spaces.
Enter confirms and opens a second dialog to name the Space. Escape closes
the current dialog and keeps the Space. CLI-created Spaces do not open the picker.
The source Space's section is preselected when it belongs to a named section.

New builds are installed alongside old ones. Detach and run `herdrc` again
to pick up client changes without stopping its running server.

Sections apply to the standalone local sidebar. The compact view and the
aggregate sidebar for multiple connected machines keep their stock layout.
