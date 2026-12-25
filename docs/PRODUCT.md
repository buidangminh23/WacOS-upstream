# Product principles: WacOS

Read this before working in this repository. Details are in `README.md`, `CONTRIBUTING.md` and `docs/`.

## Who it is for and the job it does

- A macOS-like shell for Windows 11: menu bar, Dock, Finder, Spotlight, Control Center and built-in apps (README).
- Written natively in Rust, without Electron or web views (README).
- This repository is a fork; `main` follows the upstream project.

## Main flows

- Install the full shell, only the apps, only the Mac-style title bars, or apps and title bars (README, instalador/README.txt).
- Switch themes (Golden Gate, Tahoe, Sequoia, Leopard) (README).
- Update from Settings or by running the setup again; settings stay (README).
- Quit with Ctrl+Alt+Shift+F12, or use Ctrl+Alt+Shift+F11 to bring back Explorer in an emergency (README, instalador/README.txt).
- Uninstall from Windows Settings (README).

## Product invariants

- Installs per user, without administrator rights, services or drivers, with one scheduled task, and logs what it changes (README).
- Changes to the system are reversible, with an undo recorded in `docs/registro-mudancas.txt` (docs/BRIEFING.md).
- Switching themes never changes the user's wallpaper (README).
- The options that keep the Windows taskbar and Explorer keep working that way (README).
- The title bar DLL is never loaded into games or anti-cheat software (README).
- No telemetry and no accounts; network access is limited to the hosts listed in the README (README).
- New options are off by default unless they fix a bug (CONTRIBUTING.md).
- The default interface language is English, with translations (README).

## Deliberately not done

- No C++ development: `src/` is frozen and the Rust edition in `rust-teste/` is the product.
- No third-party code, icons, fonts or sounds without a stated source and license (CONTRIBUTING.md).
- Apple icons, fonts, sounds and cursor are personal-use assets and are not part of the license (README).
- Signed releases are on the roadmap, not done (README).
- Map features do not scrape Apple Maps or reuse its tokens, and do not use CARTO tiles.

## Contribution and branches

- One topic per pull request, with a description of how it was tested (CONTRIBUTING.md).
- Personal customisations go to the fork's `minhspark/main` branch; upstream pull requests start from upstream `main`, one branch per fix, without personal-only features.
- Bring upstream in with a merge commit, not a squash.

## License

- Source-available, not open source. Copying, redistribution and commercial use need permission (README, LICENSE).
- Pull requests are released under the WacOS license (CONTRIBUTING.md).
- The AuthUX component is GPL-3.0 (README).
