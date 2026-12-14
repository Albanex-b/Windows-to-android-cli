//! Adaptateur du port `DeviceRunner` via `adb`.
//!
//! Preuve d'exécution : installe l'APK, la lance, puis lit dans logcat la
//! transcription que le runtime écrit à la fin du programme (tag `w2a`, builds
//! debug uniquement : `W2A_LINE …` puis `W2A_EXIT <code>`).

use crate::sdk::{sdk_candidates, EXE};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use w2a_app::ports::{DeviceRun, DeviceRunner};
use w2a_domain::build::DeviceInfo;
use w2a_domain::keys::{is_safe_text_char, KeyAction};
use w2a_domain::{Result, W2aError};

pub struct AdbDevice;

fn adb_path() -> PathBuf {
    sdk_candidates()
        .into_iter()
        .map(|s| s.join("platform-tools").join(format!("adb{EXE}")))
        .find(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("adb"))
}

struct Adb {
    exe: PathBuf,
    serial: String,
}

impl Adb {
    fn out(&self, args: &[&str]) -> Result<std::process::Output> {
        Command::new(&self.exe)
            .arg("-s")
            .arg(&self.serial)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| W2aError::io(&self.exe, e))
    }

    fn text(&self, args: &[&str]) -> Result<String> {
        Ok(String::from_utf8_lossy(&self.out(args)?.stdout)
            .trim()
            .to_string())
    }

    fn checked(&self, step: &str, args: &[&str]) -> Result<String> {
        let o = self.out(args)?;
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        // `adb install` peut répondre 0 avec « Failure [...] » : on lit aussi la sortie.
        if !o.status.success() || text.contains("Failure") {
            return Err(W2aError::BuildStepFailed {
                step: step.into(),
                code: o.status.code(),
                log: self.exe.clone(),
                tail: text.trim().to_string(),
            });
        }
        Ok(text)
    }
}

fn pick_device(exe: &Path) -> Result<String> {
    if let Ok(s) = std::env::var("ANDROID_SERIAL") {
        return Ok(s);
    }
    let out = Command::new(exe)
        .arg("devices")
        .stdin(Stdio::null())
        .output()
        .map_err(|_| W2aError::ToolchainMissing {
            component: "adb (platform-tools)".into(),
            searched: vec![exe.display().to_string()],
        })?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .skip(1)
        .find_map(|l| l.strip_suffix("\tdevice").map(str::to_string))
        .ok_or_else(|| W2aError::ToolchainMissing {
            component: "Android device or emulator (adb devices)".into(),
            searched: vec![
                "Démarrez un émulateur : emulator -avd <nom> -no-window -no-audio".into(),
            ],
        })
}

impl DeviceRunner for AdbDevice {
    fn run_apk(
        &self,
        apk: &Path,
        app_id: &str,
        timeout_s: u64,
        screenshot: Option<&Path>,
        keys: &[KeyAction],
    ) -> Result<DeviceRun> {
        let exe = adb_path();
        let adb = Adb {
            serial: pick_device(&exe)?,
            exe,
        };
        let device = DeviceInfo {
            serial: adb.serial.clone(),
            abi: adb.text(&["shell", "getprop", "ro.product.cpu.abi"])?,
            sdk: adb.text(&["shell", "getprop", "ro.build.version.sdk"])?,
        };
        let apk_s = apk.to_string_lossy();
        adb.checked("install", &["install", "-r", "-t", &apk_s])?;
        adb.checked("logcat-clear", &["logcat", "-c"])?;
        let _ = adb.out(&["shell", "am", "force-stop", app_id]);
        let component = format!("{app_id}/io.w2a.runtime.MainActivity");
        adb.checked("launch", &["shell", "am", "start", "-W", "-n", &component])?;

        let started = Instant::now();
        let key_shots = play_keys(&adb, keys, screenshot)?;
        let mut transcript = Vec::new();
        let mut exit_code = None;
        while started.elapsed() < Duration::from_secs(timeout_s) {
            let log = adb.text(&["logcat", "-d", "-v", "raw", "-s", "w2a:I"])?;
            let lines: Vec<&str> = log.lines().collect();
            if let Some(code) = lines.iter().find_map(|l| l.strip_prefix("W2A_EXIT ")) {
                exit_code = code.trim().parse().ok();
                transcript = lines
                    .iter()
                    .filter_map(|l| l.strip_prefix("W2A_LINE "))
                    .map(|l| l.trim_end().to_string())
                    .collect();
                break;
            }
            std::thread::sleep(Duration::from_millis(400));
        }

        let shot = match screenshot {
            Some(p) => {
                let o = adb.out(&["exec-out", "screencap", "-p"])?;
                if o.status.success() && o.stdout.starts_with(b"\x89PNG") {
                    std::fs::write(p, &o.stdout).map_err(|e| W2aError::io(p, e))?;
                    Some(p.to_path_buf())
                } else {
                    None
                }
            }
            None => None,
        };
        if exit_code.is_none() {
            return Err(W2aError::Timeout {
                step: "wait for W2A_EXIT in logcat".into(),
                seconds: timeout_s,
            });
        }
        Ok(DeviceRun {
            device,
            exit_code,
            transcript,
            screenshot: shot,
            key_shots,
        })
    }
}

/// Capture d'écran PNG vers `p` ; `None` si l'appareil n'en renvoie pas.
fn capture(adb: &Adb, p: &Path) -> Result<Option<PathBuf>> {
    let o = adb.out(&["exec-out", "screencap", "-p"])?;
    if o.status.success() && o.stdout.starts_with(b"\x89PNG") {
        std::fs::write(p, &o.stdout).map_err(|e| W2aError::io(p, e))?;
        Ok(Some(p.to_path_buf()))
    } else {
        Ok(None)
    }
}

/// Joue les actions `--keys` une fois le programme affiché.
fn play_keys(adb: &Adb, keys: &[KeyAction], screenshot: Option<&Path>) -> Result<Vec<PathBuf>> {
    let mut shots = Vec::new();
    if keys.is_empty() {
        return Ok(shots);
    }
    // Laisse au programme le temps de dessiner son premier écran.
    std::thread::sleep(Duration::from_millis(1500));
    let dir = screenshot
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_else(std::env::temp_dir);
    for action in keys {
        match action {
            KeyAction::Key { code, .. } => {
                adb.checked("keys", &["shell", "input", "keyevent", &code.to_string()])?;
            }
            KeyAction::Text(t) => {
                // Défense en profondeur : le domaine a déjà filtré, on revérifie avant le shell distant.
                if !t.chars().all(is_safe_text_char) {
                    return Err(W2aError::InvariantViolated(format!(
                        "unsafe key text reached the device adapter: {t:?}"
                    )));
                }
                adb.checked("keys", &["shell", "input", "text", t])?;
            }
            KeyAction::Wait(ms) => std::thread::sleep(Duration::from_millis(u64::from(*ms))),
            KeyAction::Shot => {
                // Petite pause : le terminal redessine de façon asynchrone.
                std::thread::sleep(Duration::from_millis(500));
                let p = dir.join(format!("screen-key-{}.png", shots.len() + 1));
                if let Some(p) = capture(adb, &p)? {
                    shots.push(p);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Ok(shots)
}
