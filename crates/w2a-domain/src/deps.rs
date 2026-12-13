//! Lecture des manifestes : nom du projet, dépendances, cibles exécutables.
//!
//! Les formats TOML sont lus avec un parseur ligne à ligne minimal (sections,
//! `clé = valeur`, tableaux multi-lignes simples) pour éviter une dépendance :
//! suffisant pour l'inspection, mais les constructions TOML exotiques (tables en
//! ligne imbriquées sur plusieurs lignes) peuvent être ignorées — c'est signalé dans
//! les limites du rapport.

use crate::model::{Dependency, Evidence, Portability, ProjectKind, Target};
use crate::scan::snippet;
use crate::source::SourceFile as FileEntry;

/// Taille maximale d'un manifeste lu (au-delà : ignoré et signalé).
pub const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Default)]
pub struct ManifestInfo {
    pub project_name: Option<String>,
    pub dependencies: Vec<Dependency>,
    pub targets: Vec<Target>,
    pub errors: Vec<String>,
}

/// Vrai si le fichier est un manifeste lu par [`parse_manifests`].
pub fn is_manifest(f: &FileEntry) -> bool {
    f.is_top_level()
        && matches!(
            f.file_name_lower().as_str(),
            "cargo.toml"
                | "package.json"
                | "go.mod"
                | "requirements.txt"
                | "pyproject.toml"
                | "cmakelists.txt"
                | "makefile"
                | "gnumakefile"
        )
}

/// Analyse les manifestes du projet. La lecture est **injectée** (`read`) : le domaine
/// ne fait aucune entrée/sortie, l'infrastructure fournit le contenu.
pub fn parse_manifests(
    files: &[FileEntry],
    read: &mut dyn FnMut(&FileEntry) -> Result<String, String>,
) -> ManifestInfo {
    let mut info = ManifestInfo::default();
    for f in files.iter().filter(|f| f.is_top_level()) {
        let name = f.file_name_lower();
        let parser: fn(&str, &str, &[FileEntry], &mut ManifestInfo) = match name.as_str() {
            "cargo.toml" => parse_cargo,
            "package.json" => parse_package_json,
            "go.mod" => parse_go_mod,
            "requirements.txt" => parse_requirements,
            "pyproject.toml" => parse_pyproject,
            "cmakelists.txt" => parse_cmake,
            "makefile" | "gnumakefile" => parse_makefile,
            _ => continue,
        };
        if f.size > MAX_MANIFEST_BYTES {
            info.errors
                .push(format!("{}: manifeste trop volumineux, ignoré", f.rel));
            continue;
        }
        match read(f) {
            Ok(text) => parser(&text, &f.rel, files, &mut info),
            Err(e) => info.errors.push(format!("{}: {e}", f.rel)),
        }
    }
    // Dédoublonnage (un même paquet peut figurer dans requirements.txt et pyproject.toml).
    let mut seen = std::collections::HashSet::new();
    info.dependencies
        .retain(|d| seen.insert((d.ecosystem.clone(), d.name.to_ascii_lowercase())));
    info
}

fn ev(file: &str, line: usize, text: &str) -> Evidence {
    Evidence {
        file: file.to_string(),
        line,
        snippet: snippet(text),
    }
}

/// Retire un commentaire TOML `# …` situé hors chaîne.
fn strip_toml_comment(line: &str) -> &str {
    let mut in_str: Option<char> = None;
    for (i, c) in line.char_indices() {
        match (in_str, c) {
            (None, '"' | '\'') => in_str = Some(c),
            (Some(q), c) if c == q => in_str = None,
            (None, '#') => return &line[..i],
            _ => {}
        }
    }
    line
}

fn first_quoted(s: &str) -> Option<String> {
    let start = s.find(['"', '\''])?;
    let q = s[start..].chars().next()?;
    let rest = &s[start + 1..];
    let end = rest.find(q)?;
    Some(rest[..end].to_string())
}

fn all_quoted(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(start) = rest.find(['"', '\'']) {
        let q = rest[start..].chars().next().unwrap_or('"');
        let after = &rest[start + 1..];
        let Some(end) = after.find(q) else { break };
        out.push(after[..end].to_string());
        rest = &after[end + 1..];
    }
    out
}

// ─────────────────────────────── Tables de portabilité ───────────────────────────

fn rust_portability(name: &str) -> (Portability, Option<&'static str>) {
    match name {
        "winapi" | "windows" | "windows-sys" | "ntapi" | "wmi" | "windows-service" | "winres"
        | "embed-resource" => (Portability::NotPortable, Some("API Windows uniquement")),
        "winreg" => (
            Portability::NotPortable,
            Some("Registre Windows : remplacer par un fichier de config"),
        ),
        "openssl" | "openssl-sys" => (
            Portability::NeedsNativeBuild,
            Some("OpenSSL à compiler avec le NDK (ou passer à rustls)"),
        ),
        _ => (Portability::Unknown, None),
    }
}

fn python_portability(name: &str) -> (Portability, Option<&'static str>) {
    match name.to_ascii_lowercase().replace('_', "-").as_str() {
        "pywin32" | "pypiwin32" | "pywinauto" | "wmi" | "comtypes" | "winshell" | "pythonnet"
        | "win10toast" => (
            Portability::NotPortable,
            Some("Paquet spécifique à Windows"),
        ),
        "windows-curses" => (
            Portability::Replaceable,
            Some("À retirer : curses est inclus dans Python hors Windows"),
        ),
        "colorama" => (
            Portability::Portable,
            Some("Sans effet hors Windows, les séquences ANSI passent directement"),
        ),
        "numpy" | "pandas" | "scipy" | "lxml" | "cryptography" | "pillow" | "psutil" | "pyyaml"
        | "cffi" | "regex" => (
            Portability::NeedsNativeBuild,
            Some("Extension C : wheel Android/musl à fournir dans le rootfs"),
        ),
        _ => (Portability::Unknown, None),
    }
}

fn npm_portability(name: &str) -> (Portability, Option<&'static str>) {
    match name {
        "node-windows" | "winreg" | "windows-registry" | "edge-js" | "robotjs"
        | "node-powershell" | "windows-shortcuts" => (
            Portability::NotPortable,
            Some("Module spécifique à Windows"),
        ),
        "ffi-napi" | "koffi" | "node-pty" | "better-sqlite3" | "sqlite3" | "serialport"
        | "sharp" | "bcrypt" | "canvas" => (
            Portability::NeedsNativeBuild,
            Some("Addon natif à recompiler pour android-arm64"),
        ),
        _ => (Portability::Unknown, None),
    }
}

fn go_portability(path: &str) -> (Portability, Option<&'static str>) {
    match path {
        "github.com/StackExchange/wmi"
        | "github.com/go-ole/go-ole"
        | "github.com/lxn/walk"
        | "github.com/lxn/win" => (
            Portability::NotPortable,
            Some("Module spécifique à Windows"),
        ),
        "github.com/mattn/go-sqlite3" => (
            Portability::NeedsNativeBuild,
            Some("cgo : nécessite le NDK (CGO_ENABLED=1)"),
        ),
        _ => (Portability::Unknown, None),
    }
}

fn native_lib_portability(lib: &str) -> Option<(Portability, &'static str)> {
    let l = lib.to_ascii_lowercase();
    let l = l.trim_end_matches(".lib");
    Some(match l {
        "ws2_32" | "wsock32" => (
            Portability::Replaceable,
            "Sockets BSD de bionic (shim WSA*)",
        ),
        "kernel32" | "msvcrt" | "ucrt" => (Portability::Replaceable, "bionic libc + shim w2a"),
        "winmm" => (
            Portability::Replaceable,
            "Minuterie : clock_gettime ; audio non supporté",
        ),
        "shlwapi" | "shell32" | "ole32" | "oleaut32" | "uuid" => {
            (Portability::NotPortable, "Shell/COM Windows")
        }
        "user32" | "gdi32" | "comctl32" | "comdlg32" | "d3d11" | "dxgi" | "opengl32" => {
            (Portability::NotPortable, "Interface graphique Windows")
        }
        "advapi32" => (Portability::NotPortable, "Registre/sécurité Windows"),
        "iphlpapi" | "psapi" | "dbghelp" | "version" | "crypt32" | "bcrypt" | "ntdll"
        | "setupapi" => (Portability::NotPortable, "API système Windows"),
        _ => return None,
    })
}

// ─────────────────────────────── Parseurs ────────────────────────────────────────

fn parse_cargo(text: &str, rel: &str, files: &[FileEntry], info: &mut ManifestInfo) {
    let mut section = String::new();
    let mut package_name: Option<String> = None;
    let mut has_bin = false;

    for (i, raw) in text.lines().enumerate() {
        let line = strip_toml_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            section = line
                .trim_matches(|c| c == '[' || c == ']')
                .trim()
                .to_string();
            // Forme `[dependencies.foo]`.
            if let Some(dep) = section.strip_prefix("dependencies.") {
                push_cargo_dep(info, dep, None, false, rel, i + 1, raw);
            }
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim().trim_matches('"');
        let val = v.trim();
        if section == "package" && key == "name" {
            package_name = first_quoted(val);
        } else if section == "bin" && key == "name" {
            if let Some(n) = first_quoted(val) {
                has_bin = true;
                info.targets.push(Target {
                    name: n,
                    kind: ProjectKind::Rust,
                    entry: ev(rel, i + 1, raw),
                });
            }
        } else if section == "dependencies" || section.ends_with(".dependencies") {
            if section.contains("dev-") || section.contains("build-") {
                continue;
            }
            let windows_only = section.contains("windows");
            let version = if val.starts_with('"') {
                first_quoted(val)
            } else {
                val.find("version").and_then(|p| first_quoted(&val[p..]))
            };
            push_cargo_dep(info, key, version, windows_only, rel, i + 1, raw);
        }
    }
    if let Some(n) = &package_name {
        info.project_name.get_or_insert_with(|| n.clone());
        if !has_bin && files.iter().any(|f| f.rel == "src/main.rs") {
            info.targets.push(Target {
                name: n.clone(),
                kind: ProjectKind::Rust,
                entry: ev("src/main.rs", 0, "binaire par défaut (src/main.rs)"),
            });
        }
    }
}

fn push_cargo_dep(
    info: &mut ManifestInfo,
    name: &str,
    version: Option<String>,
    windows_only: bool,
    rel: &str,
    line: usize,
    raw: &str,
) {
    let (portability, note) = rust_portability(name);
    let note = match (windows_only, portability) {
        (true, Portability::NotPortable) => {
            Some("Déclarée sous cfg(windows) : non compilée pour Android".to_string())
        }
        _ => note.map(str::to_string),
    };
    info.dependencies.push(Dependency {
        name: name.to_string(),
        version,
        ecosystem: "cargo".into(),
        portability,
        windows_only,
        note,
        declared_in: ev(rel, line, raw),
    });
}

fn parse_requirement(spec: &str) -> Option<(String, Option<String>, bool)> {
    let spec = spec.trim();
    if spec.is_empty() || spec.starts_with('#') || spec.starts_with('-') {
        return None;
    }
    let (req, marker) = match spec.split_once(';') {
        Some((r, m)) => (r.trim(), m.trim()),
        None => (spec, ""),
    };
    let end = req
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.'))
        .unwrap_or(req.len());
    let name = req[..end].to_string();
    if name.is_empty() {
        return None;
    }
    let version =
        Some(req[end..].trim().trim_start_matches('[').to_string()).filter(|v| !v.is_empty());
    let m = marker.replace(' ', "").to_ascii_lowercase();
    let windows_only = m.contains("sys_platform==\"win32\"")
        || m.contains("sys_platform=='win32'")
        || m.contains("platform_system==\"windows\"")
        || m.contains("platform_system=='windows'")
        || m.contains("os_name==\"nt\"")
        || m.contains("os_name=='nt'");
    Some((name, version, windows_only))
}

fn push_py_dep(info: &mut ManifestInfo, spec: &str, rel: &str, line: usize, raw: &str) {
    if let Some((name, version, windows_only)) = parse_requirement(spec) {
        let (portability, note) = python_portability(&name);
        info.dependencies.push(Dependency {
            name,
            version,
            ecosystem: "pip".into(),
            portability,
            windows_only,
            note: note.map(str::to_string),
            declared_in: ev(rel, line, raw),
        });
    }
}

fn parse_requirements(text: &str, rel: &str, _: &[FileEntry], info: &mut ManifestInfo) {
    for (i, raw) in text.lines().enumerate() {
        let spec = raw.split(" #").next().unwrap_or(raw);
        push_py_dep(info, spec, rel, i + 1, raw);
    }
}

fn parse_pyproject(text: &str, rel: &str, _: &[FileEntry], info: &mut ManifestInfo) {
    let mut section = String::new();
    let mut in_deps = false;
    for (i, raw) in text.lines().enumerate() {
        let line = strip_toml_comment(raw).trim();
        if in_deps {
            for spec in all_quoted(line) {
                push_py_dep(info, &spec, rel, i + 1, raw);
            }
            if line.contains(']') {
                in_deps = false;
            }
            continue;
        }
        if line.starts_with('[') {
            section = line
                .trim_matches(|c| c == '[' || c == ']')
                .trim()
                .to_string();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim().trim_matches('"');
        let val = v.trim();
        match (section.as_str(), key) {
            ("project" | "tool.poetry", "name") => {
                if let Some(n) = first_quoted(val) {
                    info.project_name.get_or_insert(n);
                }
            }
            ("project", "dependencies") => {
                // Les crochets peuvent contenir des marqueurs `[extra]` dans les chaînes :
                // on ne regarde la fermeture qu'en dehors des guillemets via all_quoted.
                for spec in all_quoted(val) {
                    push_py_dep(info, &spec, rel, i + 1, raw);
                }
                let outside: String = strip_quoted(val);
                in_deps = outside.contains('[') && !outside.contains(']');
            }
            ("project.scripts" | "tool.poetry.scripts", name) => info.targets.push(Target {
                name: name.to_string(),
                kind: ProjectKind::Python,
                entry: ev(rel, i + 1, raw),
            }),
            _ => {}
        }
    }
}

fn strip_quoted(s: &str) -> String {
    let mut out = String::new();
    let mut in_str: Option<char> = None;
    for c in s.chars() {
        match (in_str, c) {
            (None, '"' | '\'') => in_str = Some(c),
            (Some(q), c) if c == q => in_str = None,
            (None, c) => out.push(c),
            _ => {}
        }
    }
    out
}

fn parse_package_json(text: &str, rel: &str, _: &[FileEntry], info: &mut ManifestInfo) {
    let v: serde_json::Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(e) => {
            info.errors.push(format!("{rel}: JSON invalide ({e})"));
            return;
        }
    };
    let line_of = |needle: &str| -> (usize, String) {
        text.lines()
            .enumerate()
            .find(|(_, l)| l.contains(needle))
            .map(|(i, l)| (i + 1, l.to_string()))
            .unwrap_or((0, needle.to_string()))
    };
    let pkg_name = v.get("name").and_then(|n| n.as_str()).map(str::to_string);
    if let Some(n) = &pkg_name {
        info.project_name.get_or_insert_with(|| n.clone());
    }
    match v.get("bin") {
        Some(serde_json::Value::String(path)) => {
            let (l, s) = line_of("\"bin\"");
            let name = pkg_name.clone().unwrap_or_else(|| path.clone());
            info.targets.push(Target {
                name,
                kind: ProjectKind::Node,
                entry: ev(rel, l, &s),
            });
        }
        Some(serde_json::Value::Object(map)) => {
            for name in map.keys() {
                let (l, s) = line_of(&format!("\"{name}\""));
                info.targets.push(Target {
                    name: name.clone(),
                    kind: ProjectKind::Node,
                    entry: ev(rel, l, &s),
                });
            }
        }
        _ => {}
    }
    for section in ["dependencies", "optionalDependencies"] {
        if let Some(deps) = v.get(section).and_then(|d| d.as_object()) {
            for (name, ver) in deps {
                let (portability, note) = npm_portability(name);
                let (l, s) = line_of(&format!("\"{name}\""));
                info.dependencies.push(Dependency {
                    name: name.clone(),
                    version: ver.as_str().map(str::to_string),
                    ecosystem: "npm".into(),
                    portability,
                    windows_only: false,
                    note: note.map(str::to_string),
                    declared_in: ev(rel, l, &s),
                });
            }
        }
    }
}

fn parse_go_mod(text: &str, rel: &str, _: &[FileEntry], info: &mut ManifestInfo) {
    let mut in_block = false;
    for (i, raw) in text.lines().enumerate() {
        let line = raw.split("//").next().unwrap_or("").trim();
        if let Some(m) = line.strip_prefix("module ") {
            let m = m.trim().trim_matches('"');
            info.project_name
                .get_or_insert_with(|| m.rsplit('/').next().unwrap_or(m).to_string());
            continue;
        }
        let spec = if in_block {
            if line == ")" {
                in_block = false;
                continue;
            }
            line
        } else if line == "require (" {
            in_block = true;
            continue;
        } else if let Some(s) = line.strip_prefix("require ") {
            s
        } else {
            continue;
        };
        let mut parts = spec.split_whitespace();
        if let Some(path) = parts.next() {
            let (portability, note) = go_portability(path);
            info.dependencies.push(Dependency {
                name: path.to_string(),
                version: parts.next().map(str::to_string),
                ecosystem: "go".into(),
                portability,
                windows_only: false,
                note: note.map(str::to_string),
                declared_in: ev(rel, i + 1, raw),
            });
        }
    }
}

fn push_native_lib(info: &mut ManifestInfo, lib: &str, rel: &str, line: usize, raw: &str) {
    if let Some((portability, note)) = native_lib_portability(lib) {
        info.dependencies.push(Dependency {
            name: lib.trim_end_matches(".lib").to_ascii_lowercase(),
            version: None,
            ecosystem: "native".into(),
            portability,
            windows_only: false,
            note: Some(note.to_string()),
            declared_in: ev(rel, line, raw),
        });
    }
}

fn parse_cmake(text: &str, rel: &str, _: &[FileEntry], info: &mut ManifestInfo) {
    for (i, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        let lower = line.to_ascii_lowercase();
        if let Some(rest) = lower
            .strip_prefix("project(")
            .or_else(|| lower.strip_prefix("project ("))
        {
            // On reprend la casse d'origine à partir de la position dans `line`.
            let start = line.len() - rest.len();
            if let Some(name) = line[start..]
                .split(|c: char| c.is_whitespace() || c == ')')
                .next()
            {
                info.project_name.get_or_insert_with(|| name.to_string());
            }
        }
        if let Some(rest) = lower
            .strip_prefix("add_executable(")
            .or_else(|| lower.strip_prefix("add_executable ("))
        {
            let start = line.len() - rest.len();
            if let Some(name) = line[start..]
                .split(|c: char| c.is_whitespace() || c == ')')
                .next()
            {
                if !name.is_empty() {
                    info.targets.push(Target {
                        name: name.to_string(),
                        kind: ProjectKind::C,
                        entry: ev(rel, i + 1, raw),
                    });
                }
            }
        }
        if lower.starts_with("target_link_libraries") || lower.starts_with("link_libraries") {
            for tok in line.split(|c: char| c.is_whitespace() || c == '(' || c == ')') {
                push_native_lib(info, tok, rel, i + 1, raw);
            }
        }
    }
}

fn parse_makefile(text: &str, rel: &str, _: &[FileEntry], info: &mut ManifestInfo) {
    for (i, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("");
        for tok in line.split_whitespace() {
            if let Some(lib) = tok.strip_prefix("-l") {
                push_native_lib(info, lib, rel, i + 1, raw);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requirement_markers() {
        let (n, v, w) =
            parse_requirement("windows-curses>=2.3 ; sys_platform == \"win32\"").unwrap();
        assert_eq!(n, "windows-curses");
        assert_eq!(v.as_deref(), Some(">=2.3"));
        assert!(w);
        assert!(parse_requirement("# commentaire").is_none());
    }

    #[test]
    fn toml_comment_outside_strings() {
        assert_eq!(strip_toml_comment(r#"a = "x#y" # c"#), r#"a = "x#y" "#);
    }

    #[test]
    fn cargo_windows_only_dependency() {
        let toml = "[package]\nname = \"demo\"\n\n[dependencies]\ncrossterm = \"0.28\"\n\n[target.'cfg(windows)'.dependencies]\nwinapi = { version = \"0.3\", features = [\"x\"] }\n";
        let mut info = ManifestInfo::default();
        parse_cargo(toml, "Cargo.toml", &[], &mut info);
        assert_eq!(info.project_name.as_deref(), Some("demo"));
        let winapi = info
            .dependencies
            .iter()
            .find(|d| d.name == "winapi")
            .unwrap();
        assert!(winapi.windows_only);
        assert_eq!(winapi.version.as_deref(), Some("0.3"));
        assert_eq!(winapi.declared_in.line, 8);
    }
}
