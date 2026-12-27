//! OpenIDEA Arduino Plugin: Build, Upload and Serial Monitor commands
//! with interactive board and serial port pickers via Arduino CLI.

use openidea_plugin::host::{self, storage};
use openidea_plugin::{
    Context, Error, Invocation, NotificationLevel, PickItem, Plugin, StatusItem, register_plugin,
};
use serde::Deserialize;

#[derive(Default)]
pub struct ArduinoPlugin;

#[derive(Clone, Deserialize)]
struct DetectedPortBoard {
    name: String,
}

#[derive(Clone, Default, Deserialize)]
struct DetectedPortDetails {
    #[serde(default)]
    address: String,
    #[serde(default)]
    protocol: String,
    #[serde(default)]
    boards: Vec<DetectedPortBoard>,
}

#[derive(Clone, Deserialize)]
struct DetectedPortEntry {
    #[serde(default)]
    port: Option<DetectedPortDetails>,
    #[serde(default)]
    address: String,
    #[serde(default)]
    protocol: String,
    #[serde(default)]
    boards: Vec<DetectedPortBoard>,
    /// arduino-cli 1.x reports detected boards next to `port`, not inside it.
    #[serde(default)]
    matching_boards: Vec<DetectedPortBoard>,
}

impl DetectedPortEntry {
    fn into_details(self) -> DetectedPortDetails {
        if let Some(mut port) = self.port {
            if port.boards.is_empty() {
                port.boards = self.matching_boards;
            }
            port
        } else {
            DetectedPortDetails {
                address: self.address,
                protocol: self.protocol,
                boards: self.boards,
            }
        }
    }
}

#[derive(Deserialize)]
struct DetectedPortsOutput {
    #[serde(default)]
    detected_ports: Vec<DetectedPortEntry>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum BoardListJson {
    Wrapped(DetectedPortsOutput),
    Legacy(Vec<DetectedPortEntry>),
}

fn sanitize_port(port: &str) -> String {
    let trimmed = port.trim();
    if trimmed.to_ascii_uppercase().starts_with("COM") {
        trimmed.replace(' ', "").to_ascii_uppercase()
    } else {
        trimmed.to_owned()
    }
}

/// Ports reported by `arduino-cli board list`, or `None` when they cannot be listed.
fn detected_ports() -> Option<Vec<DetectedPortDetails>> {
    let args = ["board", "list", "--format", "json"].map(String::from);
    let output = match host::run_process("arduino-cli", &args, None) {
        Ok(output) => output,
        Err(e) => {
            host::notify(
                NotificationLevel::Warning,
                "Cannot detect serial ports",
                &e.to_string(),
            );
            return None;
        }
    };
    if output.status != Some(0) {
        return None;
    }
    let entries = match serde_json::from_str(&output.stdout).ok()? {
        BoardListJson::Wrapped(w) => w.detected_ports,
        BoardListJson::Legacy(l) => l,
    };
    Some(
        entries
            .into_iter()
            .map(DetectedPortEntry::into_details)
            .filter(|p| !p.address.trim().is_empty())
            .collect(),
    )
}

/// The deepest directory above `file` that holds an `.ino` sketch.
fn enclosing_sketch_dir(file: &str, sketches: &[String]) -> Option<String> {
    let file = file.replace('\\', "/");
    sketches
        .iter()
        .map(|s| s.replace('\\', "/"))
        .filter_map(|s| s.rsplit_once('/').map(|(dir, _)| dir.to_owned()))
        .filter(|dir| {
            file.strip_prefix(dir.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
        })
        .max_by_key(String::len)
}

impl Plugin for ArduinoPlugin {
    fn activate(&mut self, _ctx: &Context) -> Result<(), Error> {
        self.refresh_status();
        Ok(())
    }

    fn run_command(
        &mut self,
        id: &str,
        ctx: &Invocation,
        _arg: Option<&str>,
    ) -> Result<Option<String>, Error> {
        match id {
            "menu" => self.menu(ctx),
            "select-board" => self.select_board(),
            "select-port" => self.select_port(),
            "build" => self.build_sketch(ctx),
            "upload" => self.upload_sketch(ctx),
            "serial-monitor" => self.serial_monitor(ctx),
            _ => Err(Error::NotFound(format!("command {id}"))),
        }
    }
}

impl ArduinoPlugin {
    fn current_board(&self) -> Option<String> {
        storage::get("board")
            .ok()
            .flatten()
            .filter(|s| !s.trim().is_empty())
    }

    fn current_port(&self) -> Option<String> {
        storage::get("port")
            .ok()
            .flatten()
            .map(|s| sanitize_port(&s))
            .filter(|s| !s.is_empty())
    }

    /// Picker behind the Tools entry on hosts that cannot show it as a submenu.
    fn menu(&mut self, ctx: &Invocation) -> Result<Option<String>, Error> {
        let items = [
            ("build", "Build Sketch"),
            ("upload", "Upload Sketch..."),
            ("serial-monitor", "Serial Monitor..."),
            ("select-board", "Select Board"),
            ("select-port", "Select Port"),
        ]
        .map(|(id, label)| PickItem::new(id, label));
        match host::pick("Arduino", &items)? {
            Some(chosen) if chosen != "menu" => self.run_command(&chosen, ctx, None),
            _ => Ok(None),
        }
    }

    /// Shows the selected board and port in the status bar; a click changes them.
    fn refresh_status(&self) {
        let board = storage::get("board_name")
            .ok()
            .flatten()
            .or_else(|| self.current_board());
        host::set_status_item(
            "board",
            &StatusItem {
                text: board.unwrap_or_else(|| "No board".into()),
                tooltip: Some("Arduino board (click to change)".into()),
                command: Some("select-board".into()),
            },
        );
        host::set_status_item(
            "port",
            &StatusItem {
                text: self.current_port().unwrap_or_else(|| "No port".into()),
                tooltip: Some("Arduino serial port (click to change)".into()),
                command: Some("select-port".into()),
            },
        );
    }

    fn select_board(&self) -> Result<Option<String>, Error> {
        let output = host::run_process(
            "arduino-cli",
            &[
                "board".into(),
                "listall".into(),
                "--format".into(),
                "json".into(),
            ],
            None,
        )?;
        if output.status != Some(0) {
            return Err(Error::Failed(format!(
                "arduino-cli board listall failed: {}",
                output.stderr.trim()
            )));
        }
        let val: serde_json::Value = serde_json::from_str(&output.stdout)
            .map_err(|e| Error::Failed(format!("arduino-cli board listall: {e}")))?;
        let items: Vec<PickItem> = val
            .get("boards")
            .and_then(|b| b.as_array())
            .into_iter()
            .flatten()
            .filter_map(|b| {
                let name = b.get("name")?.as_str()?;
                let fqbn = b.get("fqbn")?.as_str()?;
                Some(PickItem::new(fqbn, name).description(fqbn))
            })
            .collect();
        if items.is_empty() {
            return Err(Error::Failed(
                "No boards installed. Install a core first, e.g. arduino-cli core install arduino:avr"
                    .into(),
            ));
        }

        let Some(chosen) = host::pick("Select Arduino Board", &items)? else {
            return Ok(None);
        };

        storage::set("board", &chosen)?;
        let name = items
            .iter()
            .find(|i| i.key == chosen)
            .map_or(chosen.as_str(), |i| i.label.as_str());
        storage::set("board_name", name)?;
        self.refresh_status();
        host::notify(
            NotificationLevel::Info,
            "Arduino Board Selected",
            &format!("{name} ({chosen})"),
        );
        Ok(Some(chosen))
    }

    fn select_port(&self) -> Result<Option<String>, Error> {
        let mut items = Vec::new();
        for p in detected_ports().unwrap_or_default() {
            let board_name = p
                .boards
                .first()
                .map_or("Serial Device", |b| b.name.as_str());
            let label = format!("{} ({board_name})", p.address);
            items.push(PickItem::new(&p.address, &label).description(&p.protocol));
        }

        // Add manual entry option
        items.push(
            PickItem::new("__manual__", "Enter Port Manually…")
                .description("Type COM port or device path"),
        );

        let Some(chosen) = host::pick("Select Serial Port", &items)? else {
            return Ok(None);
        };

        let final_port = if chosen == "__manual__" {
            let Some(input) = host::input(
                "Enter Serial Port (e.g. COM3 or /dev/ttyUSB0)",
                self.current_port().as_deref(),
            )?
            else {
                return Ok(None);
            };
            sanitize_port(&input)
        } else {
            sanitize_port(&chosen)
        };

        if !final_port.is_empty() {
            storage::set("port", &final_port)?;
            self.refresh_status();
            host::notify(
                NotificationLevel::Info,
                "Arduino Port Selected",
                &format!("Connected to {final_port}"),
            );
            return Ok(Some(final_port));
        }

        Ok(None)
    }

    fn active_sketch_path(&self, ctx: &Invocation) -> Result<String, Error> {
        if let Some(editor) = ctx.editor() {
            let p = editor.path();
            if p.to_ascii_lowercase().ends_with(".ino") {
                return Ok(p);
            }
        }
        if let Some(project) = ctx.project()
            && let Ok(root) = project.root()
        {
            // A header or source file belongs to the sketch around it, not the root.
            if let Some(editor) = ctx.editor()
                && let Ok(sketches) = project.find_files("**/*.ino", 500)
                && let Some(dir) = enclosing_sketch_dir(&editor.path(), &sketches)
            {
                return Ok(dir);
            }
            return Ok(root);
        }
        if let Some(editor) = ctx.editor() {
            let p = editor.path();
            if !p.is_empty() {
                return Ok(p);
            }
        }
        Err(Error::Failed("No active sketch or open project".into()))
    }

    fn build_sketch(&mut self, ctx: &Invocation) -> Result<Option<String>, Error> {
        let board = match self.current_board() {
            Some(b) => b,
            None => match self.select_board()? {
                Some(b) => b,
                None => return Ok(None),
            },
        };

        let sketch = self.active_sketch_path(ctx)?;
        let args = vec!["compile".into(), "--fqbn".into(), board.clone(), sketch];

        host::open_terminal("Arduino Build", "arduino-cli", &args)?;
        Ok(Some(format!("Build started for {board}")))
    }

    fn upload_sketch(&mut self, ctx: &Invocation) -> Result<Option<String>, Error> {
        let board = match self.current_board() {
            Some(b) => b,
            None => match self.select_board()? {
                Some(b) => b,
                None => return Ok(None),
            },
        };

        let port = match self.upload_port()? {
            Some(p) => p,
            None => return Ok(None),
        };

        let sketch = self.active_sketch_path(ctx)?;
        // Plain `upload` does not compile and would flash a stale build.
        let args = vec![
            "compile".into(),
            "--upload".into(),
            "-p".into(),
            port.clone(),
            "--fqbn".into(),
            board.clone(),
            sketch,
        ];

        host::open_terminal("Arduino Upload", "arduino-cli", &args)?;
        Ok(Some(format!("Upload started to {port} ({board})")))
    }

    /// The saved port, or a new pick when the saved one is no longer connected.
    fn upload_port(&self) -> Result<Option<String>, Error> {
        let Some(port) = self.current_port() else {
            return self.select_port();
        };
        if let Some(ports) = detected_ports()
            && !ports.iter().any(|p| sanitize_port(&p.address) == port)
        {
            host::notify(
                NotificationLevel::Warning,
                "Serial port not found",
                &format!("{port} is not connected. Select the port again."),
            );
            return self.select_port();
        }
        Ok(Some(port))
    }

    fn serial_monitor(&mut self, _ctx: &Invocation) -> Result<Option<String>, Error> {
        let port = match self.current_port() {
            Some(p) => sanitize_port(&p),
            None => match self.select_port()? {
                Some(p) => sanitize_port(&p),
                None => return Ok(None),
            },
        };

        let bauds = [
            ("9600", "9600 baud (standard)"),
            ("115200", "115200 baud (high speed)"),
            ("57600", "57600 baud"),
            ("38400", "38400 baud"),
            ("19200", "19200 baud"),
            ("4800", "4800 baud"),
        ];
        let mut bauds = bauds.to_vec();
        if let Some(last) = storage::get("baud")?
            && let Some(i) = bauds.iter().position(|(b, _)| *b == last)
        {
            bauds[..=i].rotate_right(1);
        }
        let items: Vec<_> = bauds
            .iter()
            .map(|(b, desc)| PickItem::new(b, desc))
            .collect();

        let Some(baud) = host::pick(&format!("Select Baud Rate for {port}"), &items)? else {
            return Ok(None);
        };
        storage::set("baud", &baud)?;

        let mut args = vec!["monitor".into(), "-p".into(), port.clone()];
        if let Some(board) = self.current_board() {
            args.push("-b".into());
            args.push(board);
        }
        args.push("-c".into());
        args.push(format!("baudrate={baud}"));

        host::open_terminal(
            &format!("Serial Monitor — {port} ({baud} baud)"),
            "arduino-cli",
            &args,
        )?;
        Ok(Some(format!("Serial monitor opened on {port}")))
    }
}

register_plugin!(ArduinoPlugin);

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::mock::MockHost;

    fn connect_port(host: &MockHost, address: &'static str) {
        host.on_process("arduino-cli", move |_, _| {
            Ok(openidea_plugin::ProcessOutput {
                status: Some(0),
                stdout: format!(r#"{{"detected_ports":[{{"port":{{"address":"{address}"}}}}]}}"#),
                stderr: String::new(),
            })
        });
    }

    #[test]
    fn commands_fail_when_missing_capabilities() {
        let host = MockHost::install().with_capabilities(&[]);
        host.answer_next_prompt(Some(&["arduino:avr:uno"]));
        let mut plugin = ArduinoPlugin;
        let inv = host.invocation();
        assert!(matches!(
            plugin.run_command("select-board", &inv, None),
            Err(Error::Denied(_))
        ));
    }

    #[test]
    fn board_selection_saves_to_storage() {
        let host = MockHost::install().with_capabilities(&["storage", "process:arduino-cli"]);
        host.on_process("arduino-cli", |args, _| {
            assert_eq!(args, &["board", "listall", "--format", "json"]);
            Ok(openidea_plugin::ProcessOutput {
                status: Some(0),
                stdout: r#"{"boards":[{"name":"Arduino Uno","fqbn":"arduino:avr:uno"}]}"#.into(),
                stderr: String::new(),
            })
        });
        host.answer_next_prompt(Some(&["arduino:avr:uno"]));
        let mut plugin = ArduinoPlugin;
        let inv = host.invocation();
        let res = plugin.run_command("select-board", &inv, None).unwrap();
        assert_eq!(res, Some("arduino:avr:uno".into()));
        assert_eq!(
            storage::get("board").unwrap(),
            Some("arduino:avr:uno".into())
        );
    }

    #[test]
    fn sanitize_port_normalizes_com_and_preserves_unix() {
        assert_eq!(sanitize_port(" com 14 "), "COM14");
        assert_eq!(sanitize_port("COM3"), "COM3");
        assert_eq!(sanitize_port(" /dev/ttyUSB0 "), "/dev/ttyUSB0");
    }

    #[test]
    fn port_selection_parses_wrapped_and_legacy_board_list_json() {
        use openidea_plugin::ProcessOutput;

        for (payload, expected_pick) in [
            (
                r#"{"detected_ports":[{"port":{"address":" COM 14 ","protocol":"serial"},"matching_boards":[{"name":"Arduino Uno"}]}]}"#,
                " COM 14 ",
            ),
            (
                r#"[{"address":"COM14","protocol":"serial","boards":[{"name":"Arduino Uno"}]}]"#,
                "COM14",
            ),
        ] {
            let host = MockHost::install().with_capabilities(&["storage", "process:arduino-cli"]);
            let json = payload.to_owned();
            host.on_process("arduino-cli", move |args, _| {
                assert_eq!(args, &["board", "list", "--format", "json"]);
                Ok(ProcessOutput {
                    status: Some(0),
                    stdout: json.clone(),
                    stderr: String::new(),
                })
            });
            host.answer_next_prompt(Some(&[expected_pick]));
            let mut plugin = ArduinoPlugin;
            let inv = host.invocation();
            let res = plugin.run_command("select-port", &inv, None).unwrap();
            assert_eq!(res, Some("COM14".into()));
            assert_eq!(storage::get("port").unwrap(), Some("COM14".into()));
        }
    }

    #[test]
    fn build_and_upload_open_arduino_cli_terminals() {
        let host = MockHost::install().with_capabilities(&[
            "project.read",
            "storage",
            "process:arduino-cli",
        ]);
        host.set_project_root(Some("/tmp/Blink"));
        host.open_editor("/tmp/Blink/Blink.ino", "arduino", "void setup() {}", &[]);
        storage::set("board", "arduino:avr:uno").unwrap();
        storage::set("port", "com14").unwrap();
        connect_port(&host, "COM14");

        let mut plugin = ArduinoPlugin;
        let inv = host.invocation();
        plugin.run_command("build", &inv, None).unwrap();
        plugin.run_command("upload", &inv, None).unwrap();

        let terms = host.terminals();
        assert_eq!(terms.len(), 2);
        assert_eq!(terms[0].program, "arduino-cli");
        assert_eq!(
            terms[0].args,
            vec![
                "compile",
                "--fqbn",
                "arduino:avr:uno",
                "/tmp/Blink/Blink.ino"
            ]
        );
        assert_eq!(terms[1].program, "arduino-cli");
        assert_eq!(
            terms[1].args,
            vec![
                "compile",
                "--upload",
                "-p",
                "COM14",
                "--fqbn",
                "arduino:avr:uno",
                "/tmp/Blink/Blink.ino"
            ]
        );
    }

    #[test]
    fn serial_monitor_includes_board_when_selected() {
        let host = MockHost::install().with_capabilities(&["storage", "process:arduino-cli"]);
        storage::set("board", "arduino:avr:uno").unwrap();
        storage::set("port", "COM14").unwrap();
        host.answer_next_prompt(Some(&["115200"]));

        let mut plugin = ArduinoPlugin;
        let inv = host.invocation();
        plugin.run_command("serial-monitor", &inv, None).unwrap();

        let terms = host.terminals();
        assert_eq!(terms.len(), 1);
        assert_eq!(terms[0].program, "arduino-cli");
        assert_eq!(
            terms[0].args,
            vec![
                "monitor",
                "-p",
                "COM14",
                "-b",
                "arduino:avr:uno",
                "-c",
                "baudrate=115200"
            ]
        );
    }

    #[test]
    fn build_falls_back_to_project_root_for_non_ino_editor() {
        let host = MockHost::install().with_capabilities(&[
            "project.read",
            "storage",
            "process:arduino-cli",
        ]);
        host.set_project_root(Some("/tmp/Blink"));
        host.open_editor("/tmp/Blink/helper.h", "c", "#pragma once", &[]);
        storage::set("board", "arduino:avr:uno").unwrap();

        let mut plugin = ArduinoPlugin;
        let inv = host.invocation();
        plugin.run_command("build", &inv, None).unwrap();

        let terms = host.terminals();
        assert_eq!(terms.len(), 1);
        assert_eq!(
            terms[0].args,
            vec!["compile", "--fqbn", "arduino:avr:uno", "/tmp/Blink"]
        );
    }

    #[test]
    fn select_port_manual_input_sanitizes_and_saves() {
        let host = MockHost::install().with_capabilities(&["storage", "process:arduino-cli"]);
        host.answer_next_prompt(Some(&["__manual__"]));
        host.answer_next_prompt(Some(&[" com 7 "]));

        let mut plugin = ArduinoPlugin;
        let inv = host.invocation();
        let res = plugin.run_command("select-port", &inv, None).unwrap();
        assert_eq!(res, Some("COM7".into()));
        assert_eq!(storage::get("port").unwrap(), Some("COM7".into()));
    }

    #[test]
    fn serial_monitor_cancel_baud_does_not_open_terminal() {
        let host = MockHost::install().with_capabilities(&["storage", "process:arduino-cli"]);
        storage::set("port", "COM14").unwrap();
        host.answer_next_prompt(None);

        let mut plugin = ArduinoPlugin;
        let inv = host.invocation();
        let res = plugin.run_command("serial-monitor", &inv, None).unwrap();
        assert_eq!(res, None);
        assert!(host.terminals().is_empty());
    }

    #[test]
    fn build_picks_the_sketch_around_the_open_file() {
        let host = MockHost::install().with_capabilities(&[
            "project.read",
            "storage",
            "process:arduino-cli",
        ]);
        host.set_project_root(Some("/tmp/repo"));
        host.add_file("/tmp/repo/Blink/Blink.ino", "");
        host.add_file("/tmp/repo/Fade/Fade.ino", "");
        host.open_editor("/tmp/repo/Fade/src/pins.h", "c", "#pragma once", &[]);
        storage::set("board", "arduino:avr:uno").unwrap();

        let mut plugin = ArduinoPlugin;
        let inv = host.invocation();
        plugin.run_command("build", &inv, None).unwrap();

        assert_eq!(host.terminals()[0].args[3], "/tmp/repo/Fade");
    }

    #[test]
    fn enclosing_sketch_dir_handles_windows_paths_and_prefixes() {
        let sketches = ["C:\\p\\Fade\\Fade.ino".to_owned()];
        assert_eq!(
            enclosing_sketch_dir("C:\\p\\Fade\\a.h", &sketches),
            Some("C:/p/Fade".into())
        );
        assert_eq!(enclosing_sketch_dir("C:\\p\\Fader\\a.h", &sketches), None);
    }

    #[test]
    fn upload_asks_again_when_the_saved_port_is_gone() {
        let host = MockHost::install().with_capabilities(&[
            "project.read",
            "storage",
            "process:arduino-cli",
        ]);
        host.set_project_root(Some("/tmp/Blink"));
        storage::set("board", "arduino:avr:uno").unwrap();
        storage::set("port", "COM3").unwrap();
        connect_port(&host, "COM7");
        host.answer_next_prompt(Some(&["COM7"]));

        let mut plugin = ArduinoPlugin;
        let inv = host.invocation();
        plugin.run_command("upload", &inv, None).unwrap();

        assert_eq!(host.terminals()[0].args[3], "COM7");
        assert_eq!(host.status_items()["port"].text, "COM7");
    }

    #[test]
    fn serial_monitor_remembers_the_baud_rate() {
        let host = MockHost::install().with_capabilities(&["storage", "process:arduino-cli"]);
        storage::set("port", "COM14").unwrap();
        host.answer_next_prompt(Some(&["115200"]));

        let mut plugin = ArduinoPlugin;
        let inv = host.invocation();
        plugin.run_command("serial-monitor", &inv, None).unwrap();

        assert_eq!(storage::get("baud").unwrap(), Some("115200".into()));
    }

    #[test]
    fn menu_runs_the_chosen_command() {
        let host = MockHost::install().with_capabilities(&[
            "project.read",
            "storage",
            "process:arduino-cli",
        ]);
        host.set_project_root(Some("/tmp/Blink"));
        storage::set("board", "arduino:avr:uno").unwrap();
        host.answer_next_prompt(Some(&["build"]));

        let mut plugin = ArduinoPlugin;
        let inv = host.invocation();
        plugin.run_command("menu", &inv, None).unwrap();

        assert_eq!(host.terminals()[0].args[0], "compile");
    }
}
