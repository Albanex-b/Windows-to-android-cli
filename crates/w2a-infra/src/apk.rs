//! Adaptateur du port `ApkBuilder` : chaîne de build **sans Gradle**.
//!
//! ```text
//! programme ──clang/cargo/go──► lib/<abi>/libw2a_main.so ┐
//! w2a_pty.c ──clang─────────────► lib/<abi>/libw2a_pty.so ├─ ApkPack ─► zipalign ─► apksigner ─► verify
//! manifeste + res ──aapt2──────► base.apk     │
//! runtime Java ──javac──► d8 ──► classes.dex     ┘
//! ```
//!
//! Pourquoi pas Gradle : pas de téléchargement au premier build, pas de démon, des
//! journaux étape par étape, et un build de « Hello World » en quelques secondes.
//! Un export Gradle pour Android Studio reste possible (docs/ARCHITECTURE.md).

use crate::process::{capture, Cmd, Runner};
use crate::pyruntime;
use crate::sdk::{self, AndroidToolchain};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;
use w2a_android as tpl;
use w2a_app::ports::{ApkBuilder, BuildJob, BuiltApk};
use w2a_domain::build::{ApkInfo, SigningInfo, StepRecord};
use w2a_domain::fingerprint::sha256_hex;
use w2a_domain::plan::{Abi, ConversionPlan, Signing};
use w2a_domain::{Method, ProjectKind, Result, W2aError};

#[derive(Default)]
pub struct AndroidApkBuilder {
    toolchain: OnceLock<std::result::Result<AndroidToolchain, String>>,
}

fn io<T>(path: &Path, r: std::io::Result<T>) -> Result<T> {
    r.map_err(|e| W2aError::io(path, e))
}

fn write(path: &Path, content: &[u8]) -> Result<()> {
    if let Some(p) = path.parent() {
        io(p, fs::create_dir_all(p))?;
    }
    io(path, fs::write(path, content))
}

impl AndroidApkBuilder {
    fn toolchain(&self) -> Result<AndroidToolchain> {
        // Découverte mise en cache ; l'erreur est reconstruite à chaque appel (non clonable).
        match self
            .toolchain
            .get_or_init(|| sdk::locate().map_err(|e| e.to_string()))
        {
            Ok(t) => Ok(t.clone()),
            Err(_) => sdk::locate(),
        }
    }
}

impl ApkBuilder for AndroidApkBuilder {
    fn check_toolchain(&self, plan: &ConversionPlan) -> Result<Vec<String>> {
        let tc = self.toolchain()?;
        let mut lines = tc.summary();
        let javac = tc.jdk("javac");
        if capture(&javac, &["-version"]).is_none() {
            return Err(W2aError::ToolchainMissing {
                component: "JDK 17+ (javac)".into(),
                searched: vec![javac.display().to_string()],
            });
        }
        match plan.kind {
            ProjectKind::Rust => {
                let installed = capture(Path::new("rustup"), &["target", "list", "--installed"])
                    .unwrap_or_default();
                for abi in &plan.abis {
                    if !installed.lines().any(|l| l.trim() == abi.rust_target()) {
                        return Err(W2aError::ToolchainMissing {
                            component: format!("Rust target {}", abi.rust_target()),
                            searched: vec![format!("rustup target add {}", abi.rust_target())],
                        });
                    }
                }
                lines.push(format!(
                    "rust targets: {}",
                    plan.abis
                        .iter()
                        .map(|a| a.rust_target())
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            ProjectKind::Python if plan.method == Method::Runtime => {
                let rt = pyruntime::locate()?;
                for &abi in &plan.abis {
                    rt.prefix(abi)?;
                }
                lines.push(format!(
                    "python runtime: CPython {} ({})",
                    rt.version,
                    rt.root.display()
                ));
            }
            ProjectKind::Go => {
                if capture(Path::new("go"), &["version"]).is_none() {
                    return Err(W2aError::ToolchainMissing {
                        component: "Go toolchain".into(),
                        searched: vec!["PATH".into()],
                    });
                }
            }
            _ => {}
        }
        Ok(lines)
    }

    fn build(&self, job: &BuildJob<'_>, steps: &mut Vec<StepRecord>) -> Result<BuiltApk> {
        let tc = self.toolchain()?;
        let plan = job.plan;
        let w = &job.work_dir;
        let lib_root = w.join("apk").join("lib");
        let android_dir = w.join("android");

        let mut env = Vec::new();
        if let Some(h) = &tc.java_home {
            env.push(("JAVA_HOME".to_string(), h.display().to_string()));
        }
        let mut run = Runner {
            logs_dir: &job.logs_dir,
            timeout: Duration::from_secs(job.step_timeout_s),
            steps,
            env,
        };

        // Méthode runtime Python : interpréteur officiel + assets (stdlib, application).
        let python = match &job.python_main {
            Some(main_py) => {
                let rt = pyruntime::locate()?;
                let assets = w.join("apk").join("assets");
                let started = std::time::Instant::now();
                let count = rt.stage_assets(&plan.abis, &job.source_copy, main_py, &assets)?;
                run.steps.push(StepRecord {
                    name: "python-assets".into(),
                    command: format!(
                        "stage CPython {} stdlib + app ({count} fichiers) -> {}",
                        rt.version,
                        assets.display()
                    ),
                    duration_ms: started.elapsed().as_millis() as u64,
                    exit_code: Some(0),
                    ok: true,
                    log: String::new(),
                });
                Some((rt, assets))
            }
            None => None,
        };

        // 1. Programme + PTY, pour chaque ABI.
        let pty_c = android_dir.join("jni").join("w2a_pty.c");
        write(&pty_c, tpl::PTY_C.as_bytes())?;
        for &abi in &plan.abis {
            let out_dir = lib_root.join(abi.as_str());
            io(&out_dir, fs::create_dir_all(&out_dir))?;
            let program = out_dir.join(tpl::PROGRAM_LIB_NAME);
            match &python {
                Some((rt, _)) => {
                    let launch_c = android_dir.join("jni").join("w2a_pylaunch.c");
                    write(&launch_c, tpl::PY_LAUNCH_C.as_bytes())?;
                    let prefix = rt.prefix(abi)?;
                    run.run(
                        &format!("python-launcher-{}", abi.as_str()),
                        Cmd::new(tc.clang(false))
                            .arg(format!("--target={}", abi.clang_target(plan.min_sdk)))
                            .args(["-O2", "-fPIE", "-pie", "-Wl,-z,max-page-size=16384", "-I"])
                            .arg(rt.include_dir(&prefix))
                            .arg("-o")
                            .arg(&program)
                            .arg(&launch_c)
                            .arg("-L")
                            .arg(prefix.join("lib"))
                            .arg(format!("-lpython{}", rt.version)),
                    )?;
                    for lib in rt.shared_libs(&prefix)? {
                        let name = lib.file_name().unwrap_or_default();
                        io(&lib, fs::copy(&lib, out_dir.join(name)))?;
                    }
                }
                None => compile_program(&mut run, &tc, job, abi, &program)?,
            }
            run.run(
                &format!("pty-{}", abi.as_str()),
                Cmd::new(tc.clang(false))
                    .arg(format!("--target={}", abi.clang_target(plan.min_sdk)))
                    .args([
                        "-O2",
                        "-fPIC",
                        "-shared",
                        "-Wall",
                        "-Wl,-z,max-page-size=16384",
                        "-o",
                    ])
                    .arg(out_dir.join(tpl::PTY_LIB_NAME))
                    .arg(&pty_c),
            )?;
        }

        // 2. Manifeste et ressources.
        let manifest = android_dir.join("AndroidManifest.xml");
        write(&manifest, tpl::render_manifest(plan).as_bytes())?;
        let res_dir = android_dir.join("res");
        for (rel, content) in tpl::RESOURCES {
            write(&res_dir.join(rel), content.as_bytes())?;
        }
        let res_zip = android_dir.join("res.zip");
        run.run(
            "aapt2-compile",
            Cmd::new(tc.tool("aapt2"))
                .args(["compile", "-o"])
                .arg(&res_zip)
                .arg("--dir")
                .arg(&res_dir),
        )?;
        let base_apk = w.join("base.apk");
        let link = Cmd::new(tc.tool("aapt2"))
            .args(["link", "-o"])
            .arg(&base_apk)
            .arg("-I")
            .arg(&tc.platform_jar)
            .arg("--manifest")
            .arg(&manifest)
            .args(["--min-sdk-version", &plan.min_sdk.to_string()])
            .args(["--target-sdk-version", &plan.target_sdk.to_string()]);
        run.run("aapt2-link", link.arg(&res_zip))?;

        // 3. Runtime Java → dex.
        let java_src = android_dir.join("java");
        let mut sources = Vec::new();
        for (rel, content) in tpl::RUNTIME_JAVA {
            let p = java_src.join(rel);
            write(&p, content.as_bytes())?;
            sources.push(p);
        }
        let config = java_src.join("io/w2a/runtime/W2aConfig.java");
        let py_version = python.as_ref().map(|(rt, _)| rt.version.as_str());
        write(
            &config,
            tpl::render_config_java(plan, py_version).as_bytes(),
        )?;
        sources.push(config);
        let classes = android_dir.join("classes");
        io(&classes, fs::create_dir_all(&classes))?;
        run.run(
            "javac",
            Cmd::new(tc.jdk("javac"))
                .args([
                    "-encoding",
                    "UTF-8",
                    "--release",
                    "11",
                    "-Xlint:-options",
                    "-nowarn",
                    "-classpath",
                ])
                .arg(&tc.platform_jar)
                .arg("-d")
                .arg(&classes)
                .args(&sources),
        )?;
        let class_files = list_files(&classes, "class")?;
        let dex_dir = android_dir.join("dex");
        io(&dex_dir, fs::create_dir_all(&dex_dir))?;
        run.run(
            "d8",
            Cmd::new(tc.tool("d8"))
                .args(["--release", "--min-api", &plan.min_sdk.to_string(), "--lib"])
                .arg(&tc.platform_jar)
                .arg("--output")
                .arg(&dex_dir)
                .args(&class_files),
        )?;

        // 4. Assemblage, alignement 16 Kio, signature, vérification.
        let pack = android_dir.join("tools").join("ApkPack.java");
        write(&pack, tpl::APK_PACK_JAVA.as_bytes())?;
        let unsigned = w.join("unsigned.apk");
        run.run(
            "pack",
            Cmd::new(tc.jdk("java"))
                .arg(&pack)
                .arg(&base_apk)
                .arg(&unsigned)
                .arg(dex_dir.join("classes.dex"))
                .arg(&lib_root)
                .args(python.as_ref().map(|(_, assets)| assets.clone())),
        )?;
        let aligned = w.join("aligned.apk");
        run.run(
            "zipalign",
            Cmd::new(tc.tool("zipalign"))
                .args(["-P", "16", "-f", "4"])
                .arg(&unsigned)
                .arg(&aligned),
        )?;

        let signed = w.join("app.apk");
        let debug = plan.signing == Signing::Debug;
        let sign = if debug {
            let ks = debug_keystore(&mut run, &tc)?;
            Cmd::new(tc.tool("apksigner"))
                .args(["sign", "--ks"])
                .arg(ks)
                .args([
                    "--ks-pass",
                    "pass:android",
                    "--ks-key-alias",
                    "androiddebugkey",
                    "--key-pass",
                    "pass:android",
                ])
        } else {
            // Les mots de passe restent dans l'environnement : jamais sur la ligne de commande.
            let ks = std::env::var("W2A_KEYSTORE").map_err(|_| W2aError::ToolchainMissing {
                component: "release keystore (W2A_KEYSTORE)".into(),
                searched: vec![
                    "W2A_KEYSTORE".into(),
                    "W2A_KEYSTORE_PASS".into(),
                    "W2A_KEY_ALIAS".into(),
                    "W2A_KEY_PASS".into(),
                ],
            })?;
            let alias = std::env::var("W2A_KEY_ALIAS").unwrap_or_else(|_| "release".into());
            let key_pass = if std::env::var_os("W2A_KEY_PASS").is_some() {
                "env:W2A_KEY_PASS"
            } else {
                "env:W2A_KEYSTORE_PASS"
            };
            Cmd::new(tc.tool("apksigner")).args([
                "sign",
                "--ks",
                &ks,
                "--ks-pass",
                "env:W2A_KEYSTORE_PASS",
                "--ks-key-alias",
                &alias,
                "--key-pass",
                key_pass,
            ])
        };
        run.run("sign", sign.arg("--out").arg(&signed).arg(&aligned))?;
        run.run(
            "verify-signature",
            Cmd::new(tc.tool("apksigner"))
                .args(["verify", "--verbose", "--print-certs"])
                .arg(&signed),
        )?;
        run.run(
            "verify-alignment",
            Cmd::new(tc.tool("zipalign"))
                .args(["-c", "-P", "16", "4"])
                .arg(&signed),
        )?;

        let verify_log = job
            .logs_dir
            .join(format!("{:02}-verify-signature.log", run.steps.len() - 1));
        let signing = parse_signing(&fs::read_to_string(&verify_log).unwrap_or_default(), debug);
        let bytes = io(&signed, fs::read(&signed))?;
        Ok(BuiltApk {
            path: signed,
            info: ApkInfo {
                path: String::new(),
                sha256: sha256_hex(&bytes),
                size_bytes: bytes.len() as u64,
                abis: plan.abis.iter().map(|a| a.as_str().to_string()).collect(),
                signing,
                zipalign_16k: true,
            },
        })
    }
}

/// Compile le programme de l'utilisateur pour une ABI, dans la copie des sources.
fn compile_program(
    run: &mut Runner<'_>,
    tc: &AndroidToolchain,
    job: &BuildJob<'_>,
    abi: Abi,
    out: &Path,
) -> Result<()> {
    let plan = job.plan;
    let src = &job.source_copy;
    let step = format!("compile-{}", abi.as_str());
    match plan.kind {
        ProjectKind::C | ProjectKind::Cpp => {
            if job.compile_units.is_empty() {
                return Err(W2aError::InvalidPlan(
                    "no C/C++ source file to compile".into(),
                ));
            }
            let cxx = plan.kind == ProjectKind::Cpp
                || job.compile_units.iter().any(|u| !u.ends_with(".c"));
            let mut cmd = Cmd::new(tc.clang(cxx))
                .arg(format!("--target={}", abi.clang_target(plan.min_sdk)))
                .args([
                    "-O2",
                    "-fPIE",
                    "-pie",
                    "-D_W2A_ANDROID=1",
                    "-Wl,-z,max-page-size=16384",
                ]);
            if cxx {
                cmd = cmd.args(["-static-libstdc++"]);
            }
            for d in &job.include_dirs {
                cmd = cmd.arg("-I").arg(src.join(d));
            }
            cmd = cmd
                .arg("-o")
                .arg(out)
                .args(job.compile_units.iter().map(|u| src.join(u)));
            // Code C++ : -lm et libc++ statique ; code C : libm suffit.
            run.run(&step, cmd.arg("-lm").cwd(src))
        }
        ProjectKind::Rust => {
            let triple = abi.rust_target();
            let upper = triple.to_ascii_uppercase().replace('-', "_");
            let linker = tc.clang_wrapper(&abi.clang_target(plan.min_sdk));
            let target_dir = job.work_dir.join("cargo-target");
            run.run(
                &step,
                Cmd::new("cargo")
                    .args([
                        "build",
                        "--release",
                        "--locked",
                        "--target",
                        triple,
                        "--bin",
                        &plan.target,
                        "--manifest-path",
                    ])
                    .arg(src.join("Cargo.toml"))
                    .arg("--target-dir")
                    .arg(&target_dir)
                    .env(
                        format!("CARGO_TARGET_{upper}_LINKER"),
                        linker.display().to_string(),
                    )
                    .env(
                        format!("CC_{}", triple.replace('-', "_")),
                        linker.display().to_string(),
                    )
                    .env(
                        format!("AR_{}", triple.replace('-', "_")),
                        tc.llvm_ar().display().to_string(),
                    )
                    .cwd(src),
            )
            .or_else(|e| match e {
                // Sans Cargo.lock, --locked échoue : on réessaie sans (dans la copie, jamais dans les sources).
                W2aError::BuildStepFailed { ref tail, .. }
                    if tail.contains("lock file") || tail.contains("Cargo.lock") =>
                {
                    run.run(
                        &format!("{step}-unlocked"),
                        Cmd::new("cargo")
                            .args([
                                "build",
                                "--release",
                                "--target",
                                triple,
                                "--bin",
                                &plan.target,
                                "--manifest-path",
                            ])
                            .arg(src.join("Cargo.toml"))
                            .arg("--target-dir")
                            .arg(&target_dir)
                            .env(
                                format!("CARGO_TARGET_{upper}_LINKER"),
                                linker.display().to_string(),
                            )
                            .env(
                                format!("CC_{}", triple.replace('-', "_")),
                                linker.display().to_string(),
                            )
                            .env(
                                format!("AR_{}", triple.replace('-', "_")),
                                tc.llvm_ar().display().to_string(),
                            )
                            .cwd(src),
                    )
                }
                other => Err(other),
            })?;
            let built = target_dir.join(triple).join("release").join(&plan.target);
            io(&built, fs::copy(&built, out)).map(|_| ())
        }
        ProjectKind::Go => {
            // GOOS=android impose cgo : le NDK sert de compilateur C (bionic, DNS Android).
            let cc = tc.clang_wrapper(&abi.clang_target(plan.min_sdk));
            run.run(
                &step,
                Cmd::new("go")
                    .args([
                        "build",
                        "-trimpath",
                        "-buildvcs=false",
                        "-ldflags",
                        "-s -w",
                        "-o",
                    ])
                    .arg(out)
                    .arg(".")
                    .env("GOOS", "android")
                    .env("GOARCH", abi.go_arch())
                    .env("CGO_ENABLED", "1")
                    .env("CC", cc.display().to_string())
                    .cwd(src),
            )
        }
        other => Err(W2aError::Unsupported {
            what: format!("native build for {}", other.as_str()),
            reason: "Seuls C, C++, Rust et Go sont compilés nativement.".into(),
        }),
    }
}

/// Clé de debug partagée (~/.w2a/debug.keystore), créée au premier build.
fn debug_keystore(run: &mut Runner<'_>, tc: &AndroidToolchain) -> Result<PathBuf> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let ks = home.join(".w2a").join("debug.keystore");
    if !ks.is_file() {
        if let Some(p) = ks.parent() {
            io(p, fs::create_dir_all(p))?;
        }
        run.run(
            "debug-keystore",
            Cmd::new(tc.jdk("keytool"))
                .args(["-genkeypair", "-keystore"])
                .arg(&ks)
                .args([
                    "-storepass",
                    "android",
                    "-alias",
                    "androiddebugkey",
                    "-keypass",
                    "android",
                    "-keyalg",
                    "RSA",
                    "-keysize",
                    "2048",
                    "-validity",
                    "10000",
                    "-dname",
                    "CN=w2a Debug,O=w2a,C=FR",
                ]),
        )?;
    }
    Ok(ks)
}

fn list_files(dir: &Path, ext: &str) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in io(&d, fs::read_dir(&d))?.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == ext) {
                out.push(p);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Lit la sortie de `apksigner verify --print-certs`.
fn parse_signing(text: &str, debug: bool) -> SigningInfo {
    let mut schemes = Vec::new();
    let mut cert = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("Verified using ") {
            if rest.trim_end().ends_with("true") {
                if let Some(s) = rest.split_whitespace().next() {
                    schemes.push(s.to_string());
                }
            }
        }
        if let Some(v) = line.strip_prefix("Signer #1 certificate SHA-256 digest: ") {
            cert = Some(v.trim().to_string());
        }
    }
    SigningInfo {
        debug,
        schemes,
        cert_sha256: cert,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_apksigner_output() {
        let out = "Verifies\nVerified using v1 scheme (JAR signing): false\nVerified using v2 scheme (APK Signature Scheme v2): true\nVerified using v3 scheme (APK Signature Scheme v3): true\nSigner #1 certificate SHA-256 digest: abc123\n";
        let s = parse_signing(out, true);
        assert_eq!(s.schemes, vec!["v2", "v3"]);
        assert_eq!(s.cert_sha256.as_deref(), Some("abc123"));
    }
}
