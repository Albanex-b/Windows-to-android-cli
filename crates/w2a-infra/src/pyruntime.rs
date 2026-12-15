//! Méthode runtime Python : CPython officiel pour Android (python.org, « Android
//! embeddable package »), installé par `scripts/setup-python-android.ps1` dans
//! `~/.w2a/runtimes/python/<version>/<arch>/prefix`.
//!
//! Disposition dans l'APK (même principe que le « testbed » de CPython) :
//!
//! ```text
//! lib/<abi>/libw2a_main.so        lanceur (Py_BytesMain), lié à libpython
//! lib/<abi>/libpython3.X.so       + lib*_python.so (OpenSSL, SQLite)
//! assets/python/lib/python3.X/    bibliothèque standard commune (sans tests, IDLE, Tk)
//! assets/pyabi/<abi>/      lib-dynload + sysconfig propres à l'ABI
//! assets/app/       sources du projet + __w2a_main__.py
//! assets/w2a-files.txt     index des assets à extraire
//! ```
//!
//! Au premier lancement, `PythonAssets.java` extrait ces assets dans `files/w2a-py`
//! (PYTHONHOME) : les modules natifs y sont chargés par `dlopen`, ce qu'Android
//! autorise, contrairement à `exec` depuis un dossier inscriptible.

use std::fs;
use std::path::{Path, PathBuf};
use w2a_domain::plan::Abi;
use w2a_domain::{Result, W2aError};

/// Dossiers de la bibliothèque standard inutiles sur l'appareil (~37 Mio).
const STDLIB_SKIP_DIRS: &[&str] = &[
    "test",
    "idlelib",
    "tkinter",
    "turtledemo",
    "ensurepip",
    "lib-dynload",
    "site-packages",
    "__pycache__",
];

#[derive(Debug, Clone)]
pub struct PyRuntime {
    /// `…/runtimes/python/<version>`
    pub root: PathBuf,
    /// `3.14`
    pub version: String,
}

/// Nom d'architecture des paquets python.org pour une ABI Android.
pub fn arch(abi: Abi) -> Option<&'static str> {
    match abi {
        Abi::Arm64V8a => Some("aarch64"),
        Abi::X86_64 => Some("x86_64"),
        // python.org ne publie pas de paquet 32 bits.
        Abi::ArmeabiV7a | Abi::X86 => None,
    }
}

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

fn version_key(name: &str) -> Vec<u32> {
    name.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

fn missing(searched: Vec<String>) -> W2aError {
    W2aError::ToolchainMissing {
        component: "runtime CPython pour Android (pwsh scripts/setup-python-android.ps1)".into(),
        searched,
    }
}

/// Localise le runtime : `W2A_PYTHON_RUNTIME`, sinon la version la plus récente
/// sous `~/.w2a/runtimes/python`.
pub fn locate() -> Result<PyRuntime> {
    let root = if let Some(v) = std::env::var_os("W2A_PYTHON_RUNTIME") {
        PathBuf::from(v)
    } else {
        let base = home()
            .map(|h| h.join(".w2a").join("runtimes").join("python"))
            .ok_or_else(|| missing(vec!["~/.w2a/runtimes/python".into()]))?;
        let mut versions: Vec<String> = fs::read_dir(&base)
            .map_err(|_| missing(vec![base.display().to_string()]))?
            .flatten()
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.chars().all(|c| c.is_ascii_digit() || c == '.'))
            .collect();
        versions.sort_by_key(|v| version_key(v));
        let latest = versions
            .pop()
            .ok_or_else(|| missing(vec![base.display().to_string()]))?;
        base.join(latest)
    };
    // La version « 3.X » est lue sur le disque (prefix/lib/python3.X) : jamais devinée.
    let probe = ["aarch64", "x86_64"]
        .iter()
        .map(|a| root.join(a).join("prefix").join("lib"))
        .find(|p| p.is_dir())
        .ok_or_else(|| missing(vec![root.display().to_string()]))?;
    let version = fs::read_dir(&probe)
        .map_err(|e| W2aError::io(&probe, e))?
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            e.file_name()
                .to_string_lossy()
                .strip_prefix("python")
                .filter(|v| v.contains('.') && v.chars().all(|c| c.is_ascii_digit() || c == '.'))
                .map(str::to_string)
        })
        .max_by_key(|v| version_key(v))
        .ok_or_else(|| missing(vec![probe.display().to_string()]))?;
    Ok(PyRuntime { root, version })
}

impl PyRuntime {
    pub fn prefix(&self, abi: Abi) -> Result<PathBuf> {
        let a = arch(abi).ok_or_else(|| W2aError::Unsupported {
            what: format!("runtime Python pour l'ABI {}", abi.as_str()),
            reason: "CPython pour Android n'existe qu'en arm64-v8a et x86_64 : \
       utilisez --abi arm64-v8a,x86_64."
                .into(),
        })?;
        let p = self.root.join(a).join("prefix");
        if self.libpython(&p).is_file() {
            Ok(p)
        } else {
            Err(missing(vec![p.display().to_string()]))
        }
    }

    pub fn include_dir(&self, prefix: &Path) -> PathBuf {
        prefix
            .join("include")
            .join(format!("python{}", self.version))
    }

    fn stdlib(&self, prefix: &Path) -> PathBuf {
        prefix.join("lib").join(format!("python{}", self.version))
    }

    pub fn libpython(&self, prefix: &Path) -> PathBuf {
        prefix
            .join("lib")
            .join(format!("libpython{}.so", self.version))
    }

    /// Bibliothèques partagées à placer dans `lib/<abi>/` : libpython et ses
    /// dépendances livrées (`lib*_python.so`, renommées par python.org pour ne pas
    /// entrer en conflit avec les bibliothèques système).
    pub fn shared_libs(&self, prefix: &Path) -> Result<Vec<PathBuf>> {
        let lib = prefix.join("lib");
        let mut out = vec![self.libpython(prefix)];
        for e in fs::read_dir(&lib)
            .map_err(|e| W2aError::io(&lib, e))?
            .flatten()
        {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with("lib") && name.ends_with("_python.so") && e.path().is_file() {
                out.push(e.path());
            }
        }
        out.sort();
        Ok(out)
    }

    /// Prépare `assets/` : stdlib commune, fichiers propres à chaque ABI, sources de
    /// l'application et index. Renvoie le nombre de fichiers.
    pub fn stage_assets(
        &self,
        abis: &[Abi],
        app_src: &Path,
        main_py: &str,
        assets: &Path,
    ) -> Result<usize> {
        let mut index: Vec<String> = Vec::new();
        let first = self.prefix(
            *abis
                .first()
                .ok_or_else(|| W2aError::InvalidPlan("aucune ABI dans le plan".into()))?,
        )?;
        let lib_rel = format!("python/lib/python{}", self.version);

        // 1. Bibliothèque standard (sans les fichiers propres à une ABI).
        copy_filtered(
            &self.stdlib(&first),
            &assets.join(&lib_rel),
            &lib_rel,
            &mut index,
            &|rel| {
                let top = rel.split('/').next().unwrap_or("");
                let name = rel.rsplit('/').next().unwrap_or("");
                !(STDLIB_SKIP_DIRS.contains(&top)
                    || top.starts_with("config-")
                    || name.starts_with("_sysconfigdata_")
                    || name.starts_with("_sysconfig_vars_")
                    || rel.contains("/__pycache__/")
                    || name.ends_with(".pyc"))
            },
        )?;

        // 2. Modules natifs et sysconfig, par ABI.
        for &abi in abis {
            let p = self.prefix(abi)?;
            let std = self.stdlib(&p);
            let rel_base = format!("pyabi/{}", abi.as_str());
            let dst = assets.join(&rel_base);
            copy_filtered(
                &std.join("lib-dynload"),
                &dst.join("lib-dynload"),
                &format!("{rel_base}/lib-dynload"),
                &mut index,
                &|_| true,
            )?;
            for e in fs::read_dir(&std)
                .map_err(|e| W2aError::io(&std, e))?
                .flatten()
            {
                let name = e.file_name().to_string_lossy().into_owned();
                if (name.starts_with("_sysconfigdata_") || name.starts_with("_sysconfig_vars_"))
                    && e.path().is_file()
                {
                    copy_file(&e.path(), &dst.join(&name))?;
                    index.push(format!("{rel_base}/{name}"));
                }
            }
        }

        // 3. Application : sources copiées + point d'entrée généré.
        copy_filtered(app_src, &assets.join("app"), "app", &mut index, &|rel| {
            !(rel.contains("__pycache__") || rel.ends_with(".pyc"))
        })?;
        let main_rel = "app/__w2a_main__.py";
        let main_path = assets.join(main_rel);
        fs::write(&main_path, main_py).map_err(|e| W2aError::io(&main_path, e))?;
        index.push(main_rel.into());

        index.sort();
        index.dedup();
        let idx = assets.join(w2a_android::PY_ASSET_INDEX);
        let mut text = index.join("\n");
        text.push('\n');
        fs::write(&idx, text).map_err(|e| W2aError::io(&idx, e))?;
        Ok(index.len())
    }
}

fn copy_file(src: &Path, dst: &Path) -> Result<()> {
    if let Some(p) = dst.parent() {
        fs::create_dir_all(p).map_err(|e| W2aError::io(p, e))?;
    }
    fs::copy(src, dst).map_err(|e| W2aError::io(src, e))?;
    Ok(())
}

/// Copie récursive (liens symboliques ignorés) ; `keep` reçoit le chemin relatif
/// avec des `/`. Chaque fichier copié est ajouté à `index` sous `prefix/rel`.
fn copy_filtered(
    src: &Path,
    dst: &Path,
    prefix: &str,
    index: &mut Vec<String>,
    keep: &dyn Fn(&str) -> bool,
) -> Result<()> {
    let mut stack = vec![src.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let rd = match fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && dir == src => return Ok(()),
            Err(e) => return Err(W2aError::io(&dir, e)),
        };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            let path = e.path();
            let rel = path
                .strip_prefix(src)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if !keep(&rel) {
                continue;
            }
            if ft.is_dir() {
                stack.push(path);
            } else if ft.is_file() {
                copy_file(&path, &dst.join(&rel))?;
                index.push(format!("{prefix}/{rel}"));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_64_bit_abis_have_a_runtime() {
        assert_eq!(arch(Abi::Arm64V8a), Some("aarch64"));
        assert_eq!(arch(Abi::X86_64), Some("x86_64"));
        assert_eq!(arch(Abi::ArmeabiV7a), None);
    }

    #[test]
    fn stages_stdlib_abi_files_and_app() {
        let base = std::env::temp_dir().join(format!("w2a-pyrt-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let rt_root = base.join("rt");
        for a in ["aarch64", "x86_64"] {
            let p = rt_root.join(a).join("prefix").join("lib");
            let std = p.join("python3.14");
            fs::create_dir_all(std.join("lib-dynload")).unwrap();
            fs::create_dir_all(std.join("json")).unwrap();
            fs::create_dir_all(std.join("test")).unwrap();
            fs::write(p.join("libpython3.14.so"), b"elf").unwrap();
            fs::write(p.join("libssl_python.so"), b"elf").unwrap();
            fs::write(p.join("libssl.so"), b"elf").unwrap();
            fs::write(std.join("os.py"), b"#").unwrap();
            fs::write(std.join("json").join("__init__.py"), b"#").unwrap();
            fs::write(std.join("test").join("big.py"), b"#").unwrap();
            fs::write(
                std.join(format!("_sysconfigdata__android_{a}-linux-android.py")),
                b"#",
            )
            .unwrap();
            fs::write(std.join("lib-dynload").join(format!("_ssl.{a}.so")), b"elf").unwrap();
        }
        let app = base.join("app");
        fs::create_dir_all(app.join("src")).unwrap();
        fs::write(app.join("src").join("m.py"), b"print(1)").unwrap();

        let rt = PyRuntime {
            root: rt_root,
            version: "3.14".into(),
        };
        let prefix = rt.prefix(Abi::X86_64).unwrap();
        let libs: Vec<String> = rt
            .shared_libs(&prefix)
            .unwrap()
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(libs, ["libpython3.14.so", "libssl_python.so"]);

        let assets = base.join("assets");
        rt.stage_assets(&[Abi::Arm64V8a, Abi::X86_64], &app, "MAIN", &assets)
            .unwrap();
        let index = fs::read_to_string(assets.join("w2a-files.txt")).unwrap();
        for want in [
            "python/lib/python3.14/os.py",
            "python/lib/python3.14/json/__init__.py",
            "pyabi/arm64-v8a/lib-dynload/_ssl.aarch64.so",
            "pyabi/x86_64/_sysconfigdata__android_x86_64-linux-android.py",
            "app/src/m.py",
            "app/__w2a_main__.py",
        ] {
            assert!(index.lines().any(|l| l == want), "{want} absent :\n{index}");
        }
        assert!(!index.contains("/test/"), "{index}");
        assert!(
            !index.contains("python/lib/python3.14/_sysconfigdata"),
            "{index}"
        );
        let _ = fs::remove_dir_all(&base);
    }
}
