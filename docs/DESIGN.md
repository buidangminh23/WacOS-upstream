# Design principles: WacOS

## Look and behaviour

- Match macOS closely: measurements, curves, timing and wording (docs/BRIEFING.md).
- Motion follows the display refresh rate (docs/BRIEFING.md).
- Some effects were kept on purpose while improving smoothness; ask before removing one.
- Interface text is translated; language files are in `rust-teste/comum/idioma` (README).
- New screens and layout changes are screenshotted and approved before release.
- No accent stripe on one side of a card, row or selected item.

## Code structure

- Layout: `rust-teste/{shell, apps, janelas, dialogo, comum, instalador, tools, icones}` (README).
- Shared names, glass, shadows and settings live in `comum` (README).
- A settings default may be declared in several crates; search all of them before changing it.

## Responsiveness

- The shell and title bar DLL never wait on disk, registry or another process on a window thread (README).
- Launch processes on a background thread and move other programs' windows asynchronously.
- Use the project's event hook helper (`win_events`) instead of calling `SetWinEventHook` directly, where that module exists.

## Memory and CPU budget

- The README states the current footprint; do not let changes raise it without saying so.
- The fork's goal is the lowest RAM possible, under 100 MB; do not remove wallpaper copies or pre-warmed icons to reach it without consent.

## Build and test

- Build with `powershell -File rust-teste\build-rust.ps1 -Unica`; needs rustup with the `i686-pc-windows-msvc` target, Visual Studio 2022 Build Tools and the Windows SDK (README, CONTRIBUTING.md).
- Use Windows PowerShell 5.1 for the build; PowerShell 7 breaks the resource compiler quoting.
- Run `cargo test --workspace --exclude wacos-gancho` locally; CI excludes `wacos-gancho-teste` and runs `wacos-notas` data tests separately (`.github/workflows/build.yml`).
- After a merge, build and run tests even if git merged cleanly.
- Test on a real PC before opening a pull request (CONTRIBUTING.md).
- Keep `ajustes.txt` as UTF-8 with BOM, and save Windows PowerShell 5.1 scripts with a BOM (docs/BRIEFING.md).

## Installer behaviour

- Install scripts use no inline C# and no hidden windows (README).
- The installer follows the Windows language (instalador/README.txt).
