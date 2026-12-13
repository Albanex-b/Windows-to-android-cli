//! Table des règles de détection Windows → Android.
//!
//! Approche volontairement **lexicale** (ligne par ligne) plutôt qu'un parseur par
//! langage : c'est rapide (quelques ms par millier de lignes), sans dépendance
//! lourde, et chaque constat pointe une ligne précise. Contrepartie assumée et
//! déclarée dans les limites du rapport : faux positifs possibles (code mort,
//! macros, commentaires de bloc multi-lignes) et faux négatifs (appels construits
//! dynamiquement).

use crate::model::{Category, Severity};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    CFamily,
    Rust,
    Go,
    Python,
    JavaScript,
}

impl Lang {
    pub fn from_extension(ext: &str) -> Option<Lang> {
        Some(match ext {
            "c" | "h" | "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" | "inl" => Lang::CFamily,
            "rs" => Lang::Rust,
            "go" => Lang::Go,
            "py" | "pyw" => Lang::Python,
            "js" | "mjs" | "cjs" | "ts" | "mts" | "cts" => Lang::JavaScript,
            _ => return None,
        })
    }
}

/// Informations pré-calculées une seule fois par ligne.
pub struct LineCtx<'a> {
    pub raw: &'a str,
    pub include: Option<String>,
    pub py_modules: Vec<String>,
}

impl<'a> LineCtx<'a> {
    pub fn new(raw: &'a str, lang: Lang) -> Self {
        LineCtx {
            raw,
            include: if lang == Lang::CFamily {
                include_target(raw)
            } else {
                None
            },
            py_modules: if lang == Lang::Python {
                py_imports(raw)
            } else {
                Vec::new()
            },
        }
    }
}

pub enum Pattern {
    /// Identifiant entier (bornes de mot vérifiées).
    Tokens(&'static [&'static str]),
    Substrs(&'static [&'static str]),
    /// En-tête `#include <x>` / `#include "x"` (insensible à la casse).
    Includes(&'static [&'static str]),
    /// Module Python importé (`import x`, `from x import …`, sous-modules inclus).
    PyImports(&'static [&'static str]),
    /// Module JS/TS chargé via `require('x')` ou `import … from 'x'`.
    JsModules(&'static [&'static str]),
    Custom(fn(&str) -> bool),
}

impl Pattern {
    pub fn matches(&self, ctx: &LineCtx<'_>) -> bool {
        match self {
            Pattern::Tokens(toks) => toks.iter().any(|t| contains_token(ctx.raw, t)),
            Pattern::Substrs(subs) => subs.iter().any(|s| ctx.raw.contains(s)),
            Pattern::Includes(hs) => match &ctx.include {
                Some(inc) => hs
                    .iter()
                    .any(|h| inc == h || inc.ends_with(&format!("/{h}"))),
                None => false,
            },
            Pattern::PyImports(ms) => ctx.py_modules.iter().any(|m| {
                ms.iter().any(|t| {
                    m == t || (m.starts_with(t) && m.as_bytes().get(t.len()) == Some(&b'.'))
                })
            }),
            Pattern::JsModules(ms) => {
                let l = ctx.raw;
                if !(l.contains("require(")
                    || l.contains("import ")
                    || l.contains("import(")
                    || l.contains("from "))
                {
                    return false;
                }
                ms.iter().any(|m| {
                    ['\'', '"', '`'].iter().any(|q| {
                        l.contains(&format!("{q}{m}{q}")) || l.contains(&format!("{q}{m}/"))
                    })
                })
            }
            Pattern::Custom(f) => f(ctx.raw),
        }
    }
}

pub struct Rule {
    pub id: &'static str,
    pub langs: &'static [Lang],
    pub pattern: Pattern,
    pub symbol: &'static str,
    pub category: Category,
    pub severity: Severity,
    pub description: &'static str,
    pub android_mapping: Option<&'static str>,
    /// La règle s'applique aussi aux lignes de commentaire (ex. build tags Go).
    pub in_comments: bool,
}

const CF: &[Lang] = &[Lang::CFamily];
const RS: &[Lang] = &[Lang::Rust];
const GO: &[Lang] = &[Lang::Go];
const PY: &[Lang] = &[Lang::Python];
const JS: &[Lang] = &[Lang::JavaScript];
const ALL: &[Lang] = &[
    Lang::CFamily,
    Lang::Rust,
    Lang::Go,
    Lang::Python,
    Lang::JavaScript,
];

macro_rules! rule {
    ($id:expr, $langs:expr, $pat:expr, $sym:expr, $cat:ident, $sev:ident, $desc:expr, $map:expr) => {
        Rule {
            id: $id,
            langs: $langs,
            pattern: $pat,
            symbol: $sym,
            category: Category::$cat,
            severity: Severity::$sev,
            description: $desc,
            android_mapping: $map,
            in_comments: false,
        }
    };
}

use Pattern::*;

pub static RULES: &[Rule] = &[
    // ───────────────────────────── C / C++ : en-têtes ─────────────────────────────
    rule!("c.include.windows_h", CF, Includes(&["windows.h", "windef.h", "winbase.h", "wincon.h"]),
 "windows.h", WindowsHeader, Warning,
 "En-tête Win32 : le code dépend de l'API Windows.",
 Some("Shim w2a (win32 → POSIX) ou isolation derrière #ifdef _WIN32")),
    rule!("c.include.conio_h", CF, Includes(&["conio.h"]),
 "conio.h", ConsoleApi, Warning,
 "Saisie console Windows (_getch, _kbhit).",
 Some("termios en mode non canonique + select()/poll()")),
    rule!("c.include.winsock", CF, Includes(&["winsock2.h", "winsock.h", "ws2tcpip.h"]),
 "winsock2.h", Network, Warning,
 "Sockets Winsock.",
 Some("sys/socket.h, netinet/in.h, arpa/inet.h ; WSAStartup/WSACleanup → no-op ; closesocket → close")),
    rule!("c.include.posix_compat", CF, Includes(&["io.h", "direct.h", "process.h", "tchar.h"]),
 "io.h/direct.h/process.h/tchar.h", FileSystem, Warning,
 "En-têtes CRT spécifiques à MSVC.",
 Some("unistd.h, sys/stat.h ; _mkdir(p) → mkdir(p, 0755) ; TCHAR → char (UTF-8)")),
    rule!("c.include.registry", CF, Includes(&["winreg.h"]),
 "winreg.h", Registry, Blocker,
 "Accès au registre Windows : aucun équivalent sur Android.",
 Some("Fichier de configuration dans le répertoire privé de l'app ($W2A_HOME)")),
    rule!("c.include.shell", CF, Includes(&["shlobj.h", "shlwapi.h", "shellapi.h"]),
 "shlobj.h", FileSystem, Warning,
 "Dossiers spéciaux / shell Windows.",
 Some("Variables fournies par le lanceur : HOME, TMPDIR, W2A_HOME")),
    rule!("c.include.curses", CF, Includes(&["curses.h", "ncurses.h", "pdcurses.h"]),
 "curses.h", Tui, Info,
 "Interface TUI basée sur curses.",
 Some("ncurses compilé avec le NDK + terminfo embarqué (rendu TUI)")),
    // ───────────────────────────── C / C++ : appels ───────────────────────────────
    rule!("c.win32.sleep", CF, Tokens(&["Sleep", "SleepEx"]),
 "Sleep", Threading, Warning,
 "Pause en millisecondes (Win32).",
 Some("usleep(ms * 1000) ou nanosleep()")),
    rule!("c.win32.time", CF, Tokens(&["GetTickCount", "GetTickCount64", "QueryPerformanceCounter", "QueryPerformanceFrequency", "GetSystemTime", "GetLocalTime"]),
 "GetTickCount/QueryPerformanceCounter", Win32Api, Warning,
 "Mesure du temps Win32.",
 Some("clock_gettime(CLOCK_MONOTONIC / CLOCK_REALTIME)")),
    rule!("c.win32.file", CF, Tokens(&["CreateFileA", "CreateFileW", "CreateFile", "ReadFile", "WriteFile", "CloseHandle", "DeleteFileA", "DeleteFileW", "FindFirstFileA", "FindFirstFileW", "FindNextFileA", "FindNextFileW"]),
 "CreateFile/ReadFile/WriteFile", FileSystem, Warning,
 "E/S fichiers via handles Win32.",
 Some("open/read/write/close, unlink, opendir/readdir")),
    rule!("c.win32.console", CF, Tokens(&["GetStdHandle", "SetConsoleTextAttribute", "SetConsoleCursorPosition", "GetConsoleScreenBufferInfo", "SetConsoleMode", "GetConsoleMode", "FillConsoleOutputCharacterA", "FillConsoleOutputCharacterW", "SetConsoleTitleA", "SetConsoleTitleW", "SetConsoleTitle"]),
 "SetConsoleTextAttribute/…", ConsoleApi, Warning,
 "API console Win32 (couleurs, curseur, mode).",
 Some("Séquences ANSI (SGR, CUP, ED), ioctl(TIOCGWINSZ), termios — rendu ansi")),
    rule!("c.win32.codepage", CF, Tokens(&["SetConsoleOutputCP", "SetConsoleCP"]),
 "SetConsoleOutputCP", ConsoleApi, Info,
 "Changement de page de code console.",
 Some("Inutile : le terminal w2a est en UTF-8")),
    rule!("c.crt.getch", CF, Tokens(&["_getch", "getch", "_getche", "_kbhit", "kbhit"]),
 "_getch/_kbhit", ConsoleApi, Warning,
 "Lecture clavier caractère par caractère.",
 Some("termios (ICANON/ECHO désactivés) + poll() sur stdin")),
    rule!("c.win32.gui", CF, Tokens(&["MessageBoxA", "MessageBoxW", "MessageBox", "CreateWindowExA", "CreateWindowExW", "CreateWindowEx", "RegisterClassExA", "RegisterClassExW", "GetMessageA", "GetMessageW", "DispatchMessageA", "DispatchMessageW"]),
 "MessageBox/CreateWindowEx", Gui, Blocker,
 "Fenêtres ou boîtes de dialogue Win32 : impossible dans un terminal.",
 Some("Remplacer par une sortie stderr, ou choisir le rendu gui (Compose)")),
    rule!("c.win32.winmain", CF, Tokens(&["WinMain", "wWinMain"]),
 "WinMain", Gui, Warning,
 "Point d'entrée d'application fenêtrée (sous-système GUI).",
 Some("Point d'entrée main(argc, argv)")),
    rule!("c.win32.registry", CF, Tokens(&["RegOpenKeyExA", "RegOpenKeyExW", "RegOpenKeyEx", "RegQueryValueExA", "RegQueryValueExW", "RegQueryValueEx", "RegSetValueExA", "RegSetValueExW", "RegSetValueEx", "RegCreateKeyExA", "RegCreateKeyExW", "RegCreateKeyEx", "RegCloseKey"]),
 "RegOpenKeyEx/RegQueryValueEx", Registry, Blocker,
 "Lecture/écriture du registre Windows.",
 Some("Fichier de configuration (INI/JSON) dans $W2A_HOME")),
    rule!("c.win32.dynload", CF, Tokens(&["LoadLibraryA", "LoadLibraryW", "LoadLibrary", "LoadLibraryExA", "LoadLibraryExW", "GetProcAddress", "FreeLibrary"]),
 "LoadLibrary/GetProcAddress", DynamicLoading, Warning,
 "Chargement dynamique de DLL.",
 Some("dlopen/dlsym/dlclose ; les DLL doivent être recompilées en .so")),
    rule!("c.win32.threads", CF, Tokens(&["CreateThread", "_beginthreadex", "_beginthread", "WaitForSingleObject", "WaitForMultipleObjects", "InitializeCriticalSection", "EnterCriticalSection", "LeaveCriticalSection", "CreateMutexA", "CreateMutexW", "CreateEventA", "CreateEventW"]),
 "CreateThread/WaitForSingleObject", Threading, Warning,
 "Threads et synchronisation Win32.",
 Some("pthread_create/join, pthread_mutex, pthread_cond")),
    rule!("c.win32.process", CF, Tokens(&["CreateProcessA", "CreateProcessW", "CreateProcess", "ShellExecuteA", "ShellExecuteW", "ShellExecute", "ShellExecuteExW", "WinExec"]),
 "CreateProcess/ShellExecute", Process, Warning,
 "Lancement de processus : les exécutables Windows appelés n'existent pas sur Android.",
 Some("posix_spawn/fork+exec vers des binaires embarqués dans l'APK")),
    rule!("c.win32.module_path", CF, Tokens(&["GetModuleFileNameA", "GetModuleFileNameW", "GetModuleFileName"]),
 "GetModuleFileName", FileSystem, Warning,
 "Chemin de l'exécutable courant.",
 Some("readlink(\"/proc/self/exe\") ou $W2A_APP_DIR")),
    rule!("c.win32.env", CF, Tokens(&["GetEnvironmentVariableA", "GetEnvironmentVariableW", "GetEnvironmentVariable", "SetEnvironmentVariableA", "SetEnvironmentVariableW", "ExpandEnvironmentStringsA", "ExpandEnvironmentStringsW"]),
 "GetEnvironmentVariable", Win32Api, Warning,
 "Variables d'environnement via Win32.",
 Some("getenv/setenv")),
    rule!("c.win32.known_folders", CF, Tokens(&["SHGetFolderPathA", "SHGetFolderPathW", "SHGetFolderPath", "SHGetKnownFolderPath", "GetTempPathA", "GetTempPathW"]),
 "SHGetFolderPath/GetTempPath", FileSystem, Warning,
 "Dossiers spéciaux Windows.",
 Some("$HOME, $TMPDIR, $W2A_HOME (répertoires privés de l'app)")),
    rule!("c.win32.winsock_calls", CF, Tokens(&["WSAStartup", "WSACleanup", "closesocket", "WSAGetLastError", "ioctlsocket"]),
 "WSAStartup/closesocket", Network, Warning,
 "Appels propres à Winsock.",
 Some("no-op / close / errno / ioctl")),
    rule!("c.win32.errors", CF, Tokens(&["GetLastError", "FormatMessageA", "FormatMessageW"]),
 "GetLastError", Win32Api, Info,
 "Gestion d'erreurs Win32.",
 Some("errno + strerror")),
    rule!("c.crt.msvc_names", CF, Tokens(&["_mkdir", "_getcwd", "_access", "_stricmp", "_strnicmp", "_snprintf", "_fileno", "_isatty", "_unlink", "_strdup", "fopen_s", "strcpy_s", "sprintf_s"]),
 "_mkdir/_stricmp/…_s", FileSystem, Warning,
 "Fonctions CRT préfixées MSVC ou « sécurisées » (_s).",
 Some("mkdir, getcwd, access, strcasecmp, snprintf… (macros de compatibilité dans le shim)")),
    rule!("c.msvc.pragma_lib", CF, Substrs(&["pragma comment(lib", "pragma comment (lib"]),
 "#pragma comment(lib)", DynamicLoading, Warning,
 "Liaison implicite à une bibliothèque .lib Windows.",
 Some("Déclarer la bibliothèque dans CMake (target_link_libraries) ou la retirer")),
    rule!("c.msvc.declspec", CF, Substrs(&["__declspec("]),
 "__declspec", Win32Api, Info,
 "Attribut MSVC (export DLL, alignement…).",
 Some("__attribute__((visibility(\"default\"))) / alignas")),
    rule!("c.platform.ifdef", CF, Tokens(&["_WIN32", "_WIN64", "_MSC_VER"]),
 "_WIN32", PlatformConditional, Info,
 "Code conditionné par plateforme : une branche non-Windows existe peut-être déjà.",
 None),
    // ───────────────────────────── Rust ───────────────────────────────────────────
    rule!("rust.crate.winapi", RS, Substrs(&["winapi::", "windows::Win32", "windows_sys::", "use windows::"]),
 "winapi/windows-sys", Win32Api, Warning,
 "Appels Win32 via les crates winapi/windows.",
 Some("libc / nix / std, ou crates multiplateformes (crossterm, dirs…)")),
    rule!("rust.std.os_windows", RS, Substrs(&["std::os::windows"]),
 "std::os::windows", Win32Api, Warning,
 "Extensions std spécifiques à Windows.",
 Some("std::os::unix / std::os::android")),
    rule!("rust.crate.winreg", RS, Substrs(&["winreg::"]),
 "winreg", Registry, Blocker,
 "Accès au registre Windows.",
 Some("Fichier de configuration dans $W2A_HOME")),
    rule!("rust.cfg.windows", RS, Substrs(&["cfg(windows)", "target_os = \"windows\"", "target_family = \"windows\""]),
 "cfg(windows)", PlatformConditional, Info,
 "Code conditionné par plateforme : la branche non-Windows sera compilée.",
 None),
    rule!("rust.tui", RS, Tokens(&["ratatui", "crossterm", "termion", "cursive", "tui"]),
 "ratatui/crossterm", Tui, Info,
 "Bibliothèque TUI.",
 Some("Compatible Android via le PTY du terminal w2a (rendu tui)")),
    rule!("rust.ansi", RS, Tokens(&["colored", "owo_colors", "termcolor", "yansi", "ansi_term", "console"]),
 "colored/termcolor", Ansi, Info,
 "Sortie colorée.",
 Some("Rendu ansi")),
    rule!("rust.net", RS, Substrs(&["reqwest::", "TcpStream", "TcpListener", "UdpSocket", "tokio::net", "ureq::", "hyper::"]),
 "TcpStream/reqwest", Network, Info,
 "Accès réseau.",
 Some("Permission android.permission.INTERNET")),
    // ───────────────────────────── Go ─────────────────────────────────────────────
    rule!("go.sys.windows", GO, Substrs(&["\"golang.org/x/sys/windows"]),
 "golang.org/x/sys/windows", Win32Api, Warning,
 "Paquet système spécifique à Windows.",
 Some("golang.org/x/sys/unix")),
    rule!("go.dll", GO, Substrs(&["syscall.LoadDLL", "syscall.NewLazyDLL", "windows.NewLazySystemDLL", "windows.LoadDLL", "syscall.MustLoadDLL"]),
 "syscall.NewLazyDLL", DynamicLoading, Blocker,
 "Appel direct de DLL Windows.",
 Some("Réimplémentation en Go pur ou via cgo + bibliothèque .so")),
    Rule {
        id: "go.build.windows",
        langs: GO,
        pattern: Custom(go_windows_build_tag),
        symbol: "//go:build windows",
 category: Category::PlatformConditional,
 severity: Severity::Info,
 description: "Fichier compilé uniquement pour Windows (build tag) : exclu sur Android.",
 android_mapping: Some("Vérifier qu'une variante non-Windows existe"),
 in_comments: true,
    },
    rule!("go.tui", GO, Substrs(&["\"github.com/charmbracelet/bubbletea", "\"github.com/rivo/tview", "\"github.com/gdamore/tcell", "\"github.com/nsf/termbox-go", "\"github.com/jroimartin/gocui"]),
 "bubbletea/tview/tcell", Tui, Info,
 "Bibliothèque TUI.",
 Some("Rendu tui (PTY)")),
    rule!("go.ansi", GO, Substrs(&["\"github.com/fatih/color", "\"github.com/charmbracelet/lipgloss", "\"github.com/gookit/color"]),
 "fatih/color", Ansi, Info,
 "Sortie colorée.",
 Some("Rendu ansi")),
    rule!("go.net", GO, Substrs(&["\"net/http\"", "\"net\""]),
 "net/http", Network, Info,
 "Accès réseau.",
 Some("Permission android.permission.INTERNET")),
    // ───────────────────────────── Python ─────────────────────────────────────────
    rule!("py.msvcrt", PY, PyImports(&["msvcrt"]),
 "msvcrt", ConsoleApi, Warning,
 "Saisie clavier Windows (msvcrt.getch/kbhit).",
 Some("tty + termios + select (module de compatibilité w2a)")),
    rule!("py.winreg", PY, PyImports(&["winreg", "_winreg"]),
 "winreg", Registry, Blocker,
 "Accès au registre Windows.",
 Some("Fichier de configuration dans $W2A_HOME")),
    rule!("py.pywin32", PY, PyImports(&["win32api", "win32con", "win32gui", "win32com", "win32process", "win32file", "win32console", "pywintypes", "wmi", "comtypes"]),
 "pywin32/wmi/comtypes", Win32Api, Blocker,
 "Liaisons Python vers Win32/COM/WMI.",
 Some("Réimplémentation avec la bibliothèque standard (os, subprocess, shutil)")),
    rule!("py.ctypes_windll", PY, Substrs(&["windll", "WinDLL(", "oledll"]),
 "ctypes.windll", DynamicLoading, Blocker,
 "Appel direct de DLL Windows via ctypes.",
 Some("ctypes.CDLL vers une .so recompilée, ou code Python pur")),
    rule!("py.startfile", PY, Substrs(&["os.startfile"]),
 "os.startfile", Process, Warning,
 "Ouverture d'un fichier avec l'application associée (Windows uniquement).",
 Some("Afficher le chemin à l'utilisateur ; Intent ACTION_VIEW en rendu gui")),
    rule!("py.winsound", PY, PyImports(&["winsound"]),
 "winsound", Win32Api, Warning,
 "Sons système Windows.",
 Some("Caractère BEL (\\a) ou suppression")),
    rule!("py.gui", PY, PyImports(&["tkinter", "Tkinter", "PyQt5", "PyQt6", "PySide2", "PySide6", "wx"]),
 "tkinter/Qt", Gui, Blocker,
 "Interface graphique de bureau.",
 Some("Rendu gui (Compose) ou réécriture en console")),
    rule!("py.tui", PY, PyImports(&["curses", "urwid", "textual", "blessed", "npyscreen", "prompt_toolkit", "asciimatics"]),
 "curses/textual", Tui, Info,
 "Bibliothèque TUI.",
 Some("Rendu tui (PTY + terminfo du rootfs)")),
    rule!("py.ansi", PY, PyImports(&["colorama", "termcolor", "rich", "colored", "blessings"]),
 "colorama/rich", Ansi, Info,
 "Sortie colorée.",
 Some("Rendu ansi (colorama devient transparent hors Windows)")),
    rule!("py.net", PY, PyImports(&["requests", "urllib", "urllib3", "http", "socket", "aiohttp", "httpx", "ftplib", "smtplib"]),
 "requests/socket", Network, Info,
 "Accès réseau.",
 Some("Permission android.permission.INTERNET")),
    // ───────────────────────────── JavaScript / TypeScript ───────────────────────
    rule!("js.native_windows", JS, JsModules(&["node-windows", "winreg", "windows-registry", "edge-js", "edge", "robotjs", "node-powershell"]),
 "node-windows/winreg/edge-js", Win32Api, Blocker,
 "Module Node spécifique à Windows.",
 Some("Réimplémentation en JS pur")),
    rule!("js.ffi", JS, JsModules(&["ffi-napi", "node-ffi", "koffi"]),
 "ffi-napi/koffi", DynamicLoading, Warning,
 "Appels FFI vers des bibliothèques natives.",
 Some("Bibliothèques .so recompilées avec le NDK")),
    rule!("js.platform", JS, Substrs(&["'win32'", "\"win32\""]),
 "process.platform === 'win32'", PlatformConditional, Info,
 "Code conditionné par plateforme (process.platform sera 'android').",
 None),
    rule!("js.tui", JS, JsModules(&["blessed", "neo-blessed", "ink", "terminal-kit", "blessed-contrib"]),
 "blessed/ink", Tui, Info,
 "Bibliothèque TUI.",
 Some("Rendu tui (PTY)")),
    rule!("js.ansi", JS, JsModules(&["chalk", "kleur", "picocolors", "colors", "colorette", "ansi-colors"]),
 "chalk/kleur", Ansi, Info,
 "Sortie colorée.",
 Some("Rendu ansi")),
    rule!("js.net", JS, JsModules(&["http", "https", "net", "node:http", "node:https", "node:net", "axios", "node-fetch", "undici", "ws"]),
 "http/axios", Network, Info,
 "Accès réseau.",
 Some("Permission android.permission.INTERNET")),
    rule!("js.child_process", JS, JsModules(&["child_process", "node:child_process", "execa", "cross-spawn"]),
 "child_process", Process, Info,
 "Lancement de sous-processus.",
 Some("Les commandes Windows (cmd, dir, where…) n'existent pas : vérifier chaque appel")),
    // ───────────────────────────── Tous langages ─────────────────────────────────
    rule!("any.windows_path", ALL, Custom(windows_path_literal),
 "C:\\…", WindowsPath, Warning,
 "Chemin Windows absolu en dur.",
 Some("Chemin relatif à $W2A_HOME (répertoire privé de l'app)")),
    rule!("any.windows_env", ALL, Custom(windows_env_var),
 "%APPDATA%/USERPROFILE", WindowsPath, Warning,
 "Variable d'environnement propre à Windows.",
 Some("Variables définies par le lanceur : HOME, TMPDIR, W2A_HOME")),
    rule!("any.shell_builtin", ALL, Custom(windows_shell_builtin),
 "cls/pause", ConsoleApi, Warning,
 "Commande cmd.exe (cls, pause) invoquée depuis le programme.",
 Some("cls → \\x1b[2J\\x1b[H ; pause → lecture d'une ligne sur stdin")),
    rule!("any.cmd_exe", ALL, Substrs(&["cmd.exe", "cmd /c", "powershell.exe", "\"powershell\"", "'powershell'"]),
 "cmd.exe/powershell", Process, Blocker,
 "Invocation de cmd.exe ou PowerShell : indisponibles sur Android.",
 Some("Remplacer par du code natif ou /system/bin/sh pour des commandes simples")),
    rule!("any.ansi_escape", ALL, Substrs(&["\\x1b[", "\\x1B[", "\\033[", "\\u001b[", "\\u001B[", "\\e[", "\\u{1b}["]),
 "ESC[", Ansi, Info,
 "Séquences d'échappement ANSI émises directement.",
 Some("Rendu ansi")),
];

// ─────────────────────────────── Fonctions utilitaires ───────────────────────────

fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Vrai si `tok` apparaît dans `hay` comme identifiant complet.
pub fn contains_token(hay: &str, tok: &str) -> bool {
    let bytes = hay.as_bytes();
    let mut start = 0;
    while let Some(pos) = hay[start..].find(tok) {
        let i = start + pos;
        let j = i + tok.len();
        let before_ok = i == 0 || !is_ident(bytes[i - 1]);
        let after_ok = j >= bytes.len() || !is_ident(bytes[j]);
        if before_ok && after_ok {
            return true;
        }
        // Les jetons sont ASCII : i + 1 est toujours une frontière de caractère.
        start = i + 1;
    }
    false
}

/// `#include <Windows.h>` → `Some("windows.h")`.
pub fn include_target(line: &str) -> Option<String> {
    let rest = line
        .trim_start()
        .strip_prefix('#')?
        .trim_start()
        .strip_prefix("include")?
        .trim_start();
    let close = match rest.chars().next()? {
        '<' => '>',
        '"' => '"',
        _ => return None,
    };
    let inner = &rest[1..];
    let end = inner.find(close)?;
    Some(inner[..end].trim().to_ascii_lowercase().replace('\\', "/"))
}

/// Modules importés sur une ligne Python (imports relatifs ignorés).
pub fn py_imports(line: &str) -> Vec<String> {
    let t = line.trim();
    if let Some(rest) = t.strip_prefix("import ") {
        rest.split(',')
            .filter_map(|p| p.split_whitespace().next())
            .map(str::to_string)
            .collect()
    } else if let Some(rest) = t.strip_prefix("from ") {
        rest.split_whitespace()
            .next()
            .filter(|m| !m.starts_with('.'))
            .map(|m| vec![m.to_string()])
            .unwrap_or_default()
    } else {
        Vec::new()
    }
}

/// Détecte `"C:\…"`, `'D:/…'`, `r"C:\…"` : lettre de lecteur juste après un guillemet.
pub fn windows_path_literal(line: &str) -> bool {
    let b = line.as_bytes();
    if b.len() < 4 {
        return false;
    }
    (1..b.len() - 2).any(|i| {
        matches!(b[i - 1], b'"' | b'\'' | b'`')
            && b[i].is_ascii_alphabetic()
            && b[i + 1] == b':'
            && (b[i + 2] == b'\\' || b[i + 2] == b'/')
    })
}

const WINDOWS_ENV_NAMES: &[&str] = &[
    "APPDATA",
    "LOCALAPPDATA",
    "USERPROFILE",
    "PROGRAMFILES",
    "PROGRAMDATA",
    "SYSTEMROOT",
    "WINDIR",
    "COMSPEC",
    "HOMEDRIVE",
    "HOMEPATH",
];

pub fn windows_env_var(line: &str) -> bool {
    WINDOWS_ENV_NAMES.iter().any(|n| {
        line.contains(&format!("%{n}%"))
            || line.contains(&format!("\"{n}\""))
            || line.contains(&format!("'{n}'"))
            || line.contains(&format!("$env:{n}"))
    })
}

pub fn windows_shell_builtin(line: &str) -> bool {
    ["\"cls\"", "'cls'", "\"pause\"", "'pause'"]
        .iter()
        .any(|s| line.contains(s))
}

fn go_windows_build_tag(line: &str) -> bool {
    let t = line.trim_start();
    (t.starts_with("//go:build") || t.starts_with("// +build"))
        && contains_token(t, "windows")
        && !t.contains("!windows")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_boundaries() {
        assert!(contains_token("    Sleep(100);", "Sleep"));
        assert!(!contains_token("SleepEx(1)", "Sleep"));
        assert!(!contains_token("my_Sleep(1)", "Sleep"));
        assert!(contains_token("x=getch()", "getch"));
    }

    #[test]
    fn include_parsing() {
        assert_eq!(
            include_target("#include <Windows.h>").as_deref(),
            Some("windows.h")
        );
        assert_eq!(
            include_target("  #  include \"conio.h\"").as_deref(),
            Some("conio.h")
        );
        assert_eq!(include_target("// #include <x.h>"), None);
    }

    #[test]
    fn python_imports() {
        assert_eq!(py_imports("import os, msvcrt as m"), vec!["os", "msvcrt"]);
        assert_eq!(
            py_imports("from win32com.client import Dispatch"),
            vec!["win32com.client"]
        );
        assert!(py_imports("from . import x").is_empty());
    }

    #[test]
    fn windows_paths() {
        assert!(windows_path_literal(r#"fopen("C:\\Users\\x", "r")"#));
        assert!(windows_path_literal(r#"open(r'D:/data.txt')"#));
        assert!(!windows_path_literal("a ? b : c"));
        assert!(windows_env_var(r#"os.environ.get("APPDATA")"#));
    }

    #[test]
    fn go_build_tags() {
        assert!(go_windows_build_tag("//go:build windows && amd64"));
        assert!(!go_windows_build_tag("//go:build !windows"));
    }

    #[test]
    fn rule_ids_are_unique() {
        let mut ids: Vec<_> = RULES.iter().map(|r| r.id).collect();
        ids.sort();
        let n = ids.len();
        ids.dedup();
        assert_eq!(n, ids.len());
    }
}
