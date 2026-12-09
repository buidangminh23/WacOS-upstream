# Third-party notices

## Stage Manager for Windows

The Stage Manager engine in `src/shell/palco.cpp` (parking windows off the desktop with a recovery journal, the stage and strip model, the window catalog rules and the foreground handling) is a C++ port of [stage-manager-for-windows](https://github.com/e1roy/stage-manager-for-windows) by e1roy, itself a fork of [renkai9418/stage-bar](https://github.com/renkai9418/stage-bar).

```
MIT License

Copyright (c) 2026 Renkai

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## perfect-freehand

The stroke outline in `src/notas/tinta.h` (pressure-sensitive pen and fountain-pen strokes in the Notes drawing sheet) is a C++ port of [perfect-freehand](https://github.com/steveruizok/perfect-freehand) by Steve Ruiz.

```
MIT License

Copyright (c) 2021 Stephen Ruiz Ltd

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## iPhone Mirror for Windows

The `iphone-mirror/` folder is iPhone Mirror for Windows (an AirPlay screen-mirroring receiver written in Python),
included as a separate program that WacOS launches from Control Center > Screen Mirroring > iPhone Mirroring. It is
licensed under the GNU General Public License v3.0; the full text is in `iphone-mirror/LICENSE`, and the *playfair*
FairPlay code it uses is covered by `iphone-mirror/licenses/playfair-LICENSE.md`. Credits for UxPlay, RPiPlay,
shairplay, WebDriverAgent and pymobiledevice3 are in `iphone-mirror/README.md`.

Changes made for WacOS: `install.bat` accepts `--wacos` (creates only a Start menu shortcut named
"iPhone Mirroring" and starts the app when done); `iphone_mirror/ui.py` draws the waiting-screen
address line and Wi-Fi hint as two wrapped lines inside the rounded corners, and its hover bar uses
macOS-style traffic lights with Home Screen and App Switcher buttons; the waiting screen uses a
neutral macOS-style background, a mirroring glyph and a spinner while connecting. Nothing else was modified.
