//! Découverte de la chaîne Android : SDK (build-tools, plateforme), NDK, JDK.
//!
//! Ordre de recherche du SDK : `ANDROID_HOME`, `ANDROID_SDK_ROOT`,
//! `~/.w2a/android-sdk` (installé par scripts/setup-android-sdk.*), puis les
//! emplacements par défaut d'Android Studio. Le NDK : `ANDROID_NDK_HOME`,
//! `ANDROID_NDK_ROOT`, puis `<sdk>/ndk/<version la plus haute>`.

use std::path::{Path, PathBuf};
use w2a_domain::{Result, W2aError};

#[derive(Debug, Clone)]
pub struct AndroidToolchain {
    pub sdk: PathBuf,
    pub build_tools: PathBuf,
    pub build_tools_version: String,
    pub platform_jar: PathBuf,
    pub platform: String,
    pub ndk: PathBuf,
    pub ndk_version: String,
    /// `<ndk>/toolchains/llvm/prebuilt/<hôte>/bin`
    pub llvm_bin: PathBuf,
    pub java_home: Option<PathBuf>,
}

pub const EXE: &str = if cfg!(windows) { ".exe" } else { "" };
pub const SCRIPT: &str = if cfg!(windows) { ".bat" } else { "" };
/// Les enveloppes clang du NDK par niveau d'API sont des .cmd sous Windows.
pub const CLANG_WRAPPER: &str = if cfg!(windows) { ".cmd" } else { "" };

fn host_tag() -> &'static str {
    if cfg!(windows) {
        "windows-x86_64"
    } else if cfg!(target_os = "macos") {
        "darwin-x86_64" // le NDK livre des binaires universels sous ce nom
    } else {
        "linux-x86_64"
    }
}

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

pub fn sdk_candidates() -> Vec<PathBuf> {
    let mut c = Vec::new();
    for var in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Some(v) = std::env::var_os(var) {
            c.push(PathBuf::from(v));
        }
    }
    if let Some(h) = home() {
        c.push(h.join(".w2a").join("android-sdk"));
        c.push(h.join("Android").join("Sdk"));
        c.push(h.join("Library").join("Android").join("sdk"));
    }
    if let Some(l) = std::env::var_os("LOCALAPPDATA") {
        c.push(PathBuf::from(l).join("Android").join("Sdk"));
    }
    c
}

/// Compare des versions « 36.1.0 », « 28.2.13676358 », « android-36 » numériquement.
fn version_key(s: &str) -> Vec<u64> {
    s.split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}

/// Sous-dossier de version la plus haute satisfaisant `ok`, versions pré-release exclues.
fn highest(dir: &Path, ok: impl Fn(&Path) -> bool) -> Option<(String, PathBuf)> {
    let mut best: Option<(Vec<u64>, String, PathBuf)> = None;
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.contains("rc") || name.contains("beta") || name.contains("ext") || !ok(&e.path()) {
            continue;
        }
        let key = version_key(&name);
        if best.as_ref().is_none_or(|(k, _, _)| key > *k) {
            best = Some((key, name, e.path()));
        }
    }
    best.map(|(_, n, p)| (n, p))
}

pub fn locate() -> Result<AndroidToolchain> {
    let candidates = sdk_candidates();
    let searched: Vec<String> = candidates.iter().map(|p| p.display().to_string()).collect();
    let sdk = candidates
        .into_iter()
        .find(|p| p.join("build-tools").is_dir() && p.join("platforms").is_dir())
        .ok_or_else(|| W2aError::ToolchainMissing {
            component: "Android SDK (build-tools + platforms)".into(),
            searched: searched.clone(),
        })?;

    let (build_tools_version, build_tools) = highest(&sdk.join("build-tools"), |p| {
        p.join(format!("aapt2{EXE}")).is_file() && p.join(format!("apksigner{SCRIPT}")).is_file()
    })
    .ok_or_else(|| W2aError::ToolchainMissing {
        component: "Android build-tools (aapt2, d8, zipalign, apksigner)".into(),
        searched: vec![sdk.join("build-tools").display().to_string()],
    })?;

    let (platform, platform_dir) = highest(&sdk.join("platforms"), |p| {
        p.join("android.jar").is_file()
    })
    .ok_or_else(|| W2aError::ToolchainMissing {
        component: "Android platform (android.jar)".into(),
        searched: vec![sdk.join("platforms").display().to_string()],
    })?;

    let ndk_root_env = ["ANDROID_NDK_HOME", "ANDROID_NDK_ROOT"]
        .iter()
        .filter_map(|v| std::env::var_os(v))
        .map(PathBuf::from)
        .find(|p| p.is_dir());
    let (ndk_version, ndk) = match ndk_root_env {
        Some(p) => (
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            p,
        ),
        None => highest(&sdk.join("ndk"), |p| p.join("toolchains").is_dir()).ok_or_else(|| {
            W2aError::ToolchainMissing {
                component: "Android NDK".into(),
                searched: vec![
                    "ANDROID_NDK_HOME".into(),
                    "ANDROID_NDK_ROOT".into(),
                    sdk.join("ndk").display().to_string(),
                ],
            }
        })?,
    };
    let llvm_bin = ndk
        .join("toolchains")
        .join("llvm")
        .join("prebuilt")
        .join(host_tag())
        .join("bin");
    if !llvm_bin.join(format!("clang{EXE}")).is_file() {
        return Err(W2aError::ToolchainMissing {
            component: "NDK clang".into(),
            searched: vec![llvm_bin.display().to_string()],
        });
    }

    let java_home = std::env::var_os("JAVA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.join("bin").join(format!("javac{EXE}")).is_file());

    Ok(AndroidToolchain {
        sdk,
        build_tools,
        build_tools_version,
        platform_jar: platform_dir.join("android.jar"),
        platform,
        ndk,
        ndk_version,
        llvm_bin,
        java_home,
    })
}

impl AndroidToolchain {
    pub fn tool(&self, name: &str) -> PathBuf {
        let exe = self.build_tools.join(format!("{name}{EXE}"));
        if exe.is_file() {
            exe
        } else {
            self.build_tools.join(format!("{name}{SCRIPT}"))
        }
    }

    pub fn clang(&self, cxx: bool) -> PathBuf {
        self.llvm_bin
            .join(format!("{}{EXE}", if cxx { "clang++" } else { "clang" }))
    }

    /// Enveloppe `aarch64-linux-android24-clang` (utilisée par cargo et go comme éditeur de liens/CC).
    pub fn clang_wrapper(&self, triple_with_api: &str) -> PathBuf {
        self.llvm_bin
            .join(format!("{triple_with_api}-clang{CLANG_WRAPPER}"))
    }

    pub fn llvm_ar(&self) -> PathBuf {
        self.llvm_bin.join(format!("llvm-ar{EXE}"))
    }

    /// Outil du JDK (javac, java, keytool) : JAVA_HOME d'abord, sinon le PATH.
    pub fn jdk(&self, name: &str) -> PathBuf {
        match &self.java_home {
            Some(h) => h.join("bin").join(format!("{name}{EXE}")),
            None => PathBuf::from(name),
        }
    }

    pub fn summary(&self) -> Vec<String> {
        vec![
            format!("sdk: {}", self.sdk.display()),
            format!("build-tools: {}", self.build_tools_version),
            format!("platform: {}", self.platform),
            format!("ndk: {}", self.ndk_version),
            format!(
                "jdk: {}",
                self.java_home
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "PATH".into())
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_numerically() {
        assert!(version_key("36.1.0") > version_key("36.0.0"));
        assert!(version_key("android-36") > version_key("android-9"));
        assert!(version_key("28.2.13676358") > version_key("27.3.13750724"));
    }
}
