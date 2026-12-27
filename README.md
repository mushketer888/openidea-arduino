# Arduino for OpenIDEA

Arduino sketch development support for [OpenIDEA](https://github.com/l0ng-ai/openidea), driven by [Arduino CLI](https://arduino.github.io/arduino-cli/).

## ✨ Features

- 🔨 **Build Sketch** — compiles with the selected board. The sketch is the open
  `.ino` file; for a header or source file, the nearest folder above it that
  holds an `.ino`; otherwise the project root.
- 🚀 **Upload Sketch** — compiles and then uploads, so a stale build is never
  flashed.
- 🔌 **Stale port check** — when the saved port is no longer connected, Upload
  asks for a port again.
- 📟 **Serial Monitor** — opens `arduino-cli monitor` in a terminal tab. The last
  baud rate used is listed first.
- 🧩 **Board picker** — every board of the installed Arduino cores.
- 🔍 **Port picker** — connected serial ports with the detected board names, or a
  port typed by hand.
- 📊 **Status bar** — the selected board and port; click either one to change it.

## 🛠️ Setup

1. Install [Arduino CLI](https://arduino.github.io/arduino-cli/latest/installation/).
   Arduino IDE 2 already bundles it.
2. Install the core for your board, for example (use the full path to
   `arduino-cli` if it is not on `PATH`):

   ```sh
   arduino-cli core install arduino:avr
   ```

3. OpenIDEA finds `arduino-cli` on `PATH` by itself. Otherwise point it to the
   file: Settings › Plugins, **Choose executable…** for `process:arduino-cli`.

## ⌨️ Commands

All commands are in **Tools → Arduino** and in Find Action under the `Arduino`
category.

- **Build Sketch** (`mushketer888.arduino.build`)
- **Upload Sketch...** (`mushketer888.arduino.upload`)
- **Serial Monitor...** (`mushketer888.arduino.serial-monitor`)
- **Select Board** (`mushketer888.arduino.select-board`)
- **Select Port** (`mushketer888.arduino.select-port`)

OpenIDEA 0.1.61 and older show a single **Arduino** entry in **Tools** that opens
a list of these commands.

## 🔐 Capabilities

- `project.read` — read the project root path and list its `.ino` files to find
  the sketch.
- `storage` — remember the board, the port and the baud rate.
- `process:arduino-cli` (**high risk**) — run the locally installed
  `arduino-cli`. These are the only commands the plugin runs:

| Command | When |
|---|---|
| `arduino-cli board listall --format json` | **Select Board** |
| `arduino-cli board list --format json` | **Select Port**, and the port check before **Upload** |
| `arduino-cli compile --fqbn <board> <sketch>` | **Build** |
| `arduino-cli compile --upload -p <port> --fqbn <board> <sketch>` | **Upload** |
| `arduino-cli monitor -p <port> [-b <board>] -c baudrate=<baud>` | **Serial Monitor** |

No network access of its own and no file writes.

## ⚠️ Limitations

- The commands are under the **Tools** menu: OpenIDEA does not let plugins add to a
  **Build** menu.
- The board picker lists installed cores only.
- The selected board and port are shared by all projects.
- A port that `arduino-cli board list` does not report is asked for on every
  upload.
- Close the Serial Monitor tab before uploading, as it holds the port.

## 📸 Screenshots

### Tools Menu
![Arduino submenu in the Tools menu](screenshots/06-arduino-tools-menu.png)

### Board Picker
![Board picker](screenshots/07-arduino-select-board.png)

### Build Sketch
![Build Sketch](screenshots/02-arduino-build-sketch-success.png)

### Serial Monitor Config
![Serial Monitor Config](screenshots/04-arduino-serial-monitor-dialog.png)

### Serial Monitor Live Data
![Serial Monitor Live Data](screenshots/05-arduino-serial-monitor-live-data.png)

## 🏗️ Build

```sh
rustup target add wasm32-wasip2
cargo test                                  # MockHost, no IDE needed
openidea-plugin build .                     # writes dist/plugin.wasm
openidea-plugin check .                     # manifest + package validation
openidea-plugin pack . --key publisher.key --publisher <publisher>
```

## 📝 Changelog

### 0.1.6

- 🗂️ Commands grouped under **Tools → Arduino**.
- 📊 Board and port in the status bar.
- 📁 Build and Upload find the sketch around the open header or source file.
- 🔌 Upload asks for the port again when the saved one is gone.
- 📟 Serial Monitor remembers the baud rate.

### 0.1.5

- 🧰 Commands in the **Tools** menu.
- 🚀 Upload compiles first.
- 🧩 Full list of installed boards.
- 🔍 Detected board names in the port picker.

### 0.1.4

- 🎨 Fixed the letterform of the plugin icon.

### 0.1.3

- 🎨 New plugin icon.

### 0.1.1

- 📟 The selected board is passed to Serial Monitor.
- 📦 Built against the OpenIDEA v0.1.40 SDK; more tests and documented
  capabilities.

### 0.1.0

- 🚀 Initial release: Build Sketch, Upload Sketch, Serial Monitor and board/port
  selection.

## 📄 License

[Apache-2.0](LICENSE). Not affiliated with Arduino; product names are used
descriptively.
