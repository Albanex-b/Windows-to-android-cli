//! # w2a-android — gabarits de l'APK générée
//!
//! Tous les fichiers sont embarqués à la compilation (`include_str!`) : le binaire
//! `w2a` est autonome et un gabarit ne peut pas diverger de la version de l'outil.
//!
//! Ce crate ne fait que du **rendu de texte** (substitutions échappées). L'écriture
//! sur disque et l'appel des outils Android sont dans `w2a-infra`.

use w2a_domain::plan::ConversionPlan;
use w2a_domain::Rendering;

/// Sources Java du runtime : (chemin relatif dans `java/`, contenu).
pub const RUNTIME_JAVA: &[(&str, &str)] = &[
    (
        "io/w2a/runtime/MainActivity.java",
        include_str!("../template/runtime/java/io/w2a/runtime/MainActivity.java"),
    ),
    (
        "io/w2a/runtime/Pty.java",
        include_str!("../template/runtime/java/io/w2a/runtime/Pty.java"),
    ),
    (
        "io/w2a/runtime/Session.java",
        include_str!("../template/runtime/java/io/w2a/runtime/Session.java"),
    ),
    (
        "io/w2a/runtime/TerminalEmulator.java",
        include_str!("../template/runtime/java/io/w2a/runtime/TerminalEmulator.java"),
    ),
    (
        "io/w2a/runtime/TerminalView.java",
        include_str!("../template/runtime/java/io/w2a/runtime/TerminalView.java"),
    ),
    (
        "io/w2a/runtime/Theme.java",
        include_str!("../template/runtime/java/io/w2a/runtime/Theme.java"),
    ),
    (
        "io/w2a/runtime/PythonAssets.java",
        include_str!("../template/runtime/java/io/w2a/runtime/PythonAssets.java"),
    ),
];

/// Test JVM de l'émulateur (exécuté par `cargo test -p w2a-android` si un JDK est présent).
pub const EMULATOR_TEST_JAVA: &str =
    include_str!("../template/runtime/test/io/w2a/runtime/TerminalEmulatorTest.java");

/// Source C du pseudo-terminal JNI (compilée en `libw2a_pty.so` pour chaque ABI).
pub const PTY_C: &str = include_str!("../template/runtime/jni/w2a_pty.c");

/// Méthode runtime Python : lanceur natif (`Py_BytesMain`), compilé en
/// `libw2a_main.so` et lié à `libpython3.x.so`.
pub const PY_LAUNCH_C: &str = include_str!("../template/runtime/jni/w2a_pylaunch.c");

/// Index des assets à extraire au premier lancement (méthode runtime Python).
pub const PY_ASSET_INDEX: &str = "w2a-files.txt";

/// Outil hôte d'assemblage de l'APK (`java ApkPack.java …`).
pub const APK_PACK_JAVA: &str = include_str!("../template/tools/ApkPack.java");

/// Ressources Android : (chemin relatif dans `res/`, contenu).
pub const RESOURCES: &[(&str, &str)] = &[(
    "drawable/ic_launcher.xml",
    include_str!("../template/res/drawable/ic_launcher.xml"),
)];

const MANIFEST_TEMPLATE: &str = include_str!("../template/AndroidManifest.xml");

/// Nom du binaire du programme dans `lib/<abi>/` : le préfixe `lib` et le suffixe `.so`
/// sont exigés pour que l'installateur Android l'extraie dans nativeLibraryDir.
pub const PROGRAM_LIB_NAME: &str = "libw2a_main.so";
pub const PTY_LIB_NAME: &str = "libw2a_pty.so";

/// Échappement XML pour les valeurs d'attribut.
pub fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // aapt2 interprète « @ » et « ? » en tête de valeur comme des références.
            _ => out.push(c),
        }
    }
    if out.starts_with('@') || out.starts_with('?') {
        out.insert(0, '\\');
    }
    out
}

/// Littéral de chaîne Java (guillemets inclus).
pub fn java_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || (c as u32) > 0x7e => {
                // \uXXXX : évite toute ambiguïté d'encodage du fichier source.
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{:04x}", unit));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn java_array(items: &[String]) -> String {
    let inner: Vec<String> = items.iter().map(|s| java_string(s)).collect();
    format!("{{{}}}", inner.join(", "))
}

pub fn render_manifest(plan: &ConversionPlan) -> String {
    let perms: String = plan
        .permissions
        .iter()
        .map(|p| {
            format!(
                "    <uses-permission android:name=\"{}\" />\n",
                xml_escape(p)
            )
        })
        .collect();
    MANIFEST_TEMPLATE
        .replace("{{APP_ID}}", &xml_escape(&plan.app_id))
        .replace("{{VERSION_CODE}}", &plan.version_code.to_string())
        .replace("{{VERSION_NAME}}", &xml_escape(&plan.version_name))
        .replace("{{PERMISSIONS}}", &perms)
        .replace("{{LABEL}}", &xml_escape(&plan.label))
}

/// Classe de configuration lue par le runtime (titre, rendu, arguments…).
/// `python_version` : `Some("3.14")` pour la méthode runtime Python, sinon `None`.
pub fn render_config_java(plan: &ConversionPlan, python_version: Option<&str>) -> String {
    let rendering = match plan.rendering {
        Rendering::Raw => "raw",
        Rendering::Ansi => "ansi",
        // Le rendu gui n'est pas construit : l'APK retombe sur le terminal tui.
        Rendering::Tui | Rendering::Gui => "tui",
    };
    format!(
        "/* Généré par w2a {version} — ne pas modifier. */\n\
         package io.w2a.runtime;\n\n\
         final class W2aConfig {{\n\
  \x20   private W2aConfig() {{}}\n\
  \x20   static final String TITLE = {title};\n\
         \x20   static final String PROGRAM_NAME = {prog};\n\
  \x20   static final String RENDERING = {rendering};\n\
         \x20   static final int SCROLLBACK = 2000;\n\
  \x20   static final String[] ARGS = {args};\n\
         \x20   static final String[] EXTRA_ENV = {{}};\n\
         \x20   static final boolean TRANSCRIPT_LOG = {transcript};\n\
         \x20   static final boolean PYTHON = {python};\n\
         \x20   static final String PY_VERSION = {py_version};\n\
  }}\n",
        version = w2a_domain::TOOL_VERSION,
        title = java_string(&plan.label),
        prog = java_string(&plan.target),
        rendering = java_string(rendering),
        args = java_array(&plan.args),
        // Transcription dans logcat seulement pour les builds de debug (preuve pour
        // `w2a verify`) ; jamais en release.
        transcript = plan.signing == w2a_domain::plan::Signing::Debug,
        python = python_version.is_some(),
        py_version = java_string(python_version.unwrap_or("")),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use w2a_domain::plan::{Abi, Signing, PLAN_SCHEMA_VERSION};
    use w2a_domain::{Method, ProjectKind};

    fn plan() -> ConversionPlan {
        ConversionPlan {
            schema_version: PLAN_SCHEMA_VERSION.into(),
            project_name: "p".into(),
            kind: ProjectKind::C,
            target: "hello".into(),
            app_id: "io.w2a.app.hello".into(),
            label: "Héllo <\"&\">".into(),
            version_name: "1.0".into(),
            version_code: 3,
            method: Method::Ndk,
            rendering: Rendering::Ansi,
            abis: vec![Abi::Arm64V8a],
            permissions: vec!["android.permission.INTERNET".into()],
            signing: Signing::Debug,
            args: vec!["--x".into(), "a\"b\\c".into()],
            min_sdk: 24,
            target_sdk: 36,
            source_fingerprint: "sha256:0".into(),
            compatibility_score: 100,
            confirmed: true,
            warnings: vec![],
        }
    }

    #[test]
    fn manifest_is_escaped_and_complete() {
        let m = render_manifest(&plan());
        assert!(!m.contains("{{"), "placeholder restant");
        assert!(m.contains("android:label=\"Héllo &lt;&quot;&amp;&quot;&gt;\""));
        assert!(m.contains("android.permission.INTERNET"));
        assert!(m.contains("android:versionCode=\"3\""));
        assert!(m.contains("extractNativeLibs=\"true\""));
    }

    #[test]
    fn config_java_escapes_strings() {
        let j = render_config_java(&plan(), None);
        assert!(
            j.contains(r#"static final String[] ARGS = {"--x", "a\"b\\c"};"#),
            "{j}"
        );
        assert!(j.contains("\\u00e9"), "accent échappé : {j}");
        assert!(j.contains("RENDERING = \"ansi\""));
        assert!(j.contains("PYTHON = false"));
        let p = render_config_java(&plan(), Some("3.14"));
        assert!(
            p.contains("PYTHON = true") && p.contains("PY_VERSION = \"3.14\""),
            "{p}"
        );
    }

    #[test]
    fn leading_at_sign_is_not_a_resource_reference() {
        assert_eq!(xml_escape("@app"), "\\@app");
    }

    /// Exécute le test JVM de l'émulateur si un JDK est disponible ; sinon le signale
    /// explicitement (pas de faux vert silencieux).
    #[test]
    fn terminal_emulator_jvm_tests() {
        use std::process::Command;
        if Command::new("javac").arg("-version").output().is_err() {
            eprintln!("SKIP terminal_emulator_jvm_tests : javac introuvable");
            return;
        }
        let dir = std::env::temp_dir().join(format!("w2a-emu-{}", std::process::id()));
        let src = dir.join("src");
        std::fs::create_dir_all(&src).unwrap();
        let emu = RUNTIME_JAVA
            .iter()
            .find(|(p, _)| p.ends_with("TerminalEmulator.java"))
            .unwrap()
            .1;
        std::fs::write(src.join("TerminalEmulator.java"), emu).unwrap();
        std::fs::write(src.join("TerminalEmulatorTest.java"), EMULATOR_TEST_JAVA).unwrap();
        let out = dir.join("out");
        let st = Command::new("javac")
            .args(["-encoding", "UTF-8", "-d"])
            .arg(&out)
            .arg(src.join("TerminalEmulator.java"))
            .arg(src.join("TerminalEmulatorTest.java"))
            .status()
            .unwrap();
        assert!(st.success(), "javac a échoué");
        let res = Command::new("java")
            .arg("-cp")
            .arg(&out)
            .arg("io.w2a.runtime.TerminalEmulatorTest")
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            res.status.success(),
            "{}",
            String::from_utf8_lossy(&res.stdout)
        );
    }
}
