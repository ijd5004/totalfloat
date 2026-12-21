//! `cargo xtask extension`: pack a built `totalfloat.exe` into the extension
//! Claude Desktop installs on Windows, and check a packed one by starting it
//! the way Claude Desktop does (docs/RELEASING.md).
//!
//! An extension is a zip named `.mcpb` that holds `manifest.json` and the
//! files it names. The format is Anthropic's MCPB:
//! <https://github.com/modelcontextprotocol/mcpb/blob/main/MANIFEST.md>.

use std::error::Error;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use serde_json::{Value, json};
use zip::write::SimpleFileOptions;

/// The manifest without its version, and the icon it names.
const SOURCE: &str = "install/claude-desktop";
const MANIFEST: &str = "manifest.json";
/// What the manifest's paths call the folder the extension is unpacked into.
const DIRNAME: &str = "${__dirname}";

#[derive(Debug, clap::Subcommand)]
pub enum Action {
    /// Pack a built program into a new `.mcpb` file.
    Pack {
        /// The Windows program, such as target/release/totalfloat.exe.
        #[arg(long)]
        exe: PathBuf,
        /// The file to write; an existing one is never replaced.
        #[arg(long)]
        out: PathBuf,
    },
    /// Unpack a `.mcpb` file, start it the way Claude Desktop does, and check
    /// that it answers with the manifest's version.
    Check { file: PathBuf },
}

/// Packs `exe` into a new extension at `out`.
///
/// # Errors
///
/// A file that can't be read or written, or an `out` that exists.
pub fn pack(root: &Path, exe: &Path, out: &Path) -> Result<(), Box<dyn Error>> {
    let source = root.join(SOURCE);
    let manifest = manifest(&read(&source.join(MANIFEST))?)?;
    let program = text(&manifest, "/server/entry_point")?;
    let icon = text(&manifest, "/icon")?;
    let files = [
        (MANIFEST, serde_json::to_vec_pretty(&manifest)?, 0o644),
        (icon, read(&source.join(icon))?, 0o644),
        ("LICENSE", read(&root.join("LICENSE"))?, 0o644),
        (program, read(exe)?, 0o755),
    ];
    let mut zip = zip::ZipWriter::new(
        File::create_new(out).map_err(|error| format!("{}: {error}", out.display()))?,
    );
    for (name, bytes, mode) in files {
        zip.start_file(name, SimpleFileOptions::default().unix_permissions(mode))?;
        zip.write_all(&bytes)?;
    }
    zip.finish()?;
    Ok(())
}

/// Unpacks `file`, starts the command its manifest names, and asks it for its
/// version and tools.
///
/// # Errors
///
/// A file the manifest names that isn't there, a program that doesn't start or
/// answer, one that offers no tools, or one whose version isn't the
/// manifest's.
pub fn check(file: &Path) -> Result<(), Box<dyn Error>> {
    let folder = tempfile::tempdir()?;
    let zip = File::open(file).map_err(|error| format!("{}: {error}", file.display()))?;
    zip::ZipArchive::new(zip)?.extract(folder.path())?;
    let manifest: Value = serde_json::from_slice(&read(&folder.path().join(MANIFEST))?)?;
    for field in ["/icon", "/server/entry_point"] {
        let name = text(&manifest, field)?;
        if !folder.path().join(name).is_file() {
            return Err(format!("the manifest's {field} names {name}, which isn't packed").into());
        }
    }

    let (version, tools) = ask(&manifest, folder.path())?;
    let expected = text(&manifest, "/version")?;
    if version != expected {
        return Err(
            format!("the manifest says version {expected}, and the program {version}").into(),
        );
    }
    if tools == 0 {
        return Err("the program offers no tools".into());
    }
    println!("{}: version {version}, {tools} tools", file.display());
    Ok(())
}

/// Starts the manifest's command, as unpacked in `folder`, and returns the
/// version and the number of tools it reports.
fn ask(manifest: &Value, folder: &Path) -> Result<(String, usize), Box<dyn Error>> {
    let folder = folder.to_str().ok_or("the temporary folder isn't UTF-8")?;
    let command = text(manifest, "/server/mcp_config/command")?.replace(DIRNAME, folder);
    let args: Vec<String> = manifest
        .pointer("/server/mcp_config/args")
        .and_then(Value::as_array)
        .ok_or("the manifest has no /server/mcp_config/args")?
        .iter()
        .filter_map(Value::as_str)
        .map(|arg| arg.replace(DIRNAME, folder))
        .collect();
    let mut server = Command::new(&command)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| format!("{command}: {error}"))?;
    let asked = talk(&mut server);
    if asked.is_err() {
        // Windows can't delete the unpacked program while it runs.
        let _ = server.kill();
        let _ = server.wait();
    }
    asked
}

/// The handshake Claude Desktop starts with, then a request for the tools.
fn talk(server: &mut Child) -> Result<(String, usize), Box<dyn Error>> {
    let mut input = server.stdin.take().ok_or("no stdin")?;
    let mut output = BufReader::new(server.stdout.take().ok_or("no stdout")?);

    let hello = json!({
        "protocolVersion": "2025-06-18",
        "capabilities": {},
        "clientInfo": { "name": "xtask", "version": "0" },
    });
    send(
        &mut input,
        &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": hello }),
    )?;
    let about = answer(&mut output, 1)?;
    send(
        &mut input,
        &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
    )?;
    send(
        &mut input,
        &json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
    )?;
    let listed = answer(&mut output, 2)?;
    // The program ends when its input does.
    drop(input);
    let status = server.wait()?;
    if !status.success() {
        return Err(format!("the program ended with {status}").into());
    }
    let tools = listed.pointer("/result/tools").and_then(Value::as_array);
    Ok((
        text(&about, "/result/serverInfo/version")?.to_owned(),
        tools.map_or(0, Vec::len),
    ))
}

fn send(input: &mut impl Write, message: &Value) -> Result<(), Box<dyn Error>> {
    writeln!(input, "{message}")?;
    Ok(input.flush()?)
}

/// The reply to request `id`, passing over notifications.
fn answer(output: &mut impl BufRead, id: u64) -> Result<Value, Box<dyn Error>> {
    loop {
        let mut line = String::new();
        if output.read_line(&mut line)? == 0 {
            return Err("the program ended without answering".into());
        }
        let message: Value = serde_json::from_str(&line)?;
        if message.get("id").and_then(Value::as_u64) != Some(id) {
            continue;
        }
        if let Some(error) = message.get("error") {
            return Err(format!("the program answered with an error: {error}").into());
        }
        return Ok(message);
    }
}

/// The committed manifest with the workspace's version, the one the program
/// reports.
fn manifest(source: &[u8]) -> Result<Value, Box<dyn Error>> {
    let mut manifest: Value = serde_json::from_slice(source)?;
    let fields = manifest
        .as_object_mut()
        .ok_or("the manifest isn't an object")?;
    if fields.contains_key("version") {
        return Err(format!("{SOURCE}/{MANIFEST} has a version; the workspace sets it").into());
    }
    fields.insert("version".to_owned(), env!("CARGO_PKG_VERSION").into());
    Ok(manifest)
}

fn text<'a>(value: &'a Value, field: &str) -> Result<&'a str, Box<dyn Error>> {
    value
        .pointer(field)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("no {field}").into())
}

fn read(path: &Path) -> Result<Vec<u8>, Box<dyn Error>> {
    fs::read(path).map_err(|error| format!("{}: {error}", path.display()).into())
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;

    fn root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
    }

    /// Packs a stand-in for the program and returns the folder and the file.
    fn packed(program: &[u8]) -> (tempfile::TempDir, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let exe = folder.path().join("built.exe");
        fs::write(&exe, program).unwrap();
        let out = folder.path().join("totalfloat.mcpb");
        pack(&root(), &exe, &out).unwrap();
        (folder, out)
    }

    #[test]
    fn the_extension_holds_the_program_and_what_the_manifest_names() {
        let (_folder, out) = packed(b"program");
        let mut zip = zip::ZipArchive::new(File::open(out).unwrap()).unwrap();
        let names: Vec<_> = zip
            .file_names()
            .map(|name| name.unwrap().into_owned())
            .collect();
        assert_eq!(
            names,
            ["manifest.json", "icon.png", "LICENSE", "totalfloat.exe"]
        );
        let mut program = Vec::new();
        zip.by_name("totalfloat.exe")
            .unwrap()
            .read_to_end(&mut program)
            .unwrap();
        assert_eq!(program, b"program");

        let manifest: Value =
            serde_json::from_reader(zip.by_name("manifest.json").unwrap()).unwrap();
        assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(
            manifest["server"]["mcp_config"],
            json!({ "command": "${__dirname}/totalfloat.exe", "args": ["mcp"] })
        );
        assert_eq!(manifest["compatibility"]["platforms"], json!(["win32"]));
    }

    #[test]
    fn an_existing_file_is_never_replaced() {
        let (folder, out) = packed(b"program");
        let error = pack(&root(), &folder.path().join("built.exe"), &out).unwrap_err();
        assert!(error.to_string().contains("totalfloat.mcpb"), "{error}");
    }

    #[test]
    fn a_version_in_the_committed_manifest_is_refused() {
        let error = manifest(br#"{"version": "1.0.0"}"#).unwrap_err();
        assert!(error.to_string().contains("has a version"), "{error}");
    }

    /// A shell script stands in for the program, so this runs on Unix only.
    /// The release workflow checks the real one on Windows.
    #[cfg(unix)]
    #[test]
    fn the_check_starts_the_program_and_compares_versions() {
        let stand_in = |version: &str, tools: &str| {
            format!(
                "#!/bin/sh\n[ \"$1\" = mcp ] || exit 1\nread -r _\n\
                 echo '{{\"id\":1,\"result\":{{\"serverInfo\":{{\"version\":\"{version}\"}}}}}}'\n\
                 read -r _\nread -r _\necho '{{\"id\":2,\"result\":{{\"tools\":[{tools}]}}}}'\n"
            )
        };
        let result = |program: &str| {
            let (_folder, out) = packed(program.as_bytes());
            check(&out).map_err(|error| error.to_string())
        };
        let version = env!("CARGO_PKG_VERSION");
        assert_eq!(result(&stand_in(version, "{}")), Ok(()));
        let older = result(&stand_in("0.0.1", "{}")).unwrap_err();
        assert!(older.contains("and the program 0.0.1"), "{older}");
        let none = result(&stand_in(version, "")).unwrap_err();
        assert!(none.contains("no tools"), "{none}");
        let refused = result("#!/bin/sh\nread -r _\necho '{\"method\":\"note\"}'\necho '{\"id\":1,\"error\":{\"message\":\"no\"}}'\n").unwrap_err();
        assert!(refused.contains(r#"error: {"message":"no"}"#), "{refused}");
        let silent = result("#!/bin/sh\nread -r _\n").unwrap_err();
        assert!(silent.contains("without answering"), "{silent}");
    }
}
