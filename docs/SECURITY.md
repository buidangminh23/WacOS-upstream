# Security principles: WacOS

The shell runs for the whole session and loads DLLs into other programs. A fault can affect unrelated applications.

## Data handled and secrets

- No telemetry and no accounts (README).
- Assistant API keys and the macosicons key are stored encrypted with Windows DPAPI and are never written to settings or logs (README, `rust-teste/apps/ajustes`).
- Clipboard history is encrypted per user (README).
- Never repeat a stored API key in output (docs/BRIEFING.md).
- Test screenshots and audio material that contain personal data stay out of git (.gitignore).

## Network

- Only the hosts listed in the README are contacted; search suggestions from Google can be turned off (README).
- Downloaded model files are checked against SHA-256.

## Permissions and system changes

- Per-user install, no administrator, no services or drivers (README).
- Do not edit Windows system files; prefer per-user registry and the project's own files (docs/BRIEFING.md).
- Warn and wait for approval before irreversible actions such as removing files or setting policies (docs/BRIEFING.md).
- Do not register the shell as the Windows Winlogon shell on a real PC (docs/BRIEFING.md).
- Never type account passwords or PINs for the user (docs/BRIEFING.md).
- The custom sign-in screen (AuthUX) is experimental for accounts with online sign-in; test real sign-in and keep a way to restore before reinstalling it.

## Running the shell on a real PC

- Do not close or kill the user's apps without asking (docs/BRIEFING.md).
- Avoid simulated keyboard and mouse input on a real PC (docs/BRIEFING.md).
- Restart the shell through its restart message, not by force, and batch restarts while warning the user.
- When another program behaves oddly, suspect the injected DLLs first.
- Load only validated DLL images.

## Updates and release

- Updates are numbered `build-N`, checked by SHA-256, and replace only programs, icons and sounds (README).
- Releases are not code signed yet, so Windows and antivirus tools may warn; the known Defender false positive is described in `docs/defender-falso-positivo.md` (README, instalador/README.txt).
- `tools/publicar.ps1` pushes and creates a release on the upstream repository; it is not a build step for this fork (tools/publicar.ps1).
- CI has read-only repository permission and pins actions by commit (`.github/workflows/build.yml`).

## Assets and licensing

- Do not distribute Apple sounds, icons, fonts or cursors beyond what the README allows (README, .gitignore).
- Any added third-party code, icon, font or sound states its source and license (CONTRIBUTING.md). Existing notices are in `THIRD-PARTY-NOTICES.md` (THIRD-PARTY-NOTICES.md).

## Note on sources

- `docs/BRIEFING.md` was written by the upstream author for an older C++ layout; its safety rules are kept here, its build instructions are outdated (docs/BRIEFING.md, README).
