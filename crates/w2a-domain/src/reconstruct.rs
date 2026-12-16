//! Reconstruction d'un programme console Windows **sans code source**.
//!
//! Un `.exe` ne s'exécute pas sur Android. Le parcours retenu est :
//!
//! 1. analyser le binaire avec REA (reverse-engineer-anything : Ghidra, IDA ou Kuna)
//!    s'il est installé ;
//! 2. reconstruire un code C portable dans un espace de travail séparé ;
//! 3. prouver l'équivalence par **tests différentiels** : on capture la sortie du
//!    binaire d'origine sur Windows (cas de référence), puis on compare celle du
//!    programme reconstruit, sur l'hôte puis sur Android (`w2a verify`).
//!
//! « Mêmes fonctionnalités » ne veut dire ici que « mêmes sorties sur les cas
//! capturés » : la couverture dépend des cas fournis. Ce module est pur (aucune E/S).

use serde::{Deserialize, Serialize};

use crate::{Result, W2aError};

pub const RECONSTRUCT_SCHEMA_VERSION: &str = "1";
/// Manifeste de l'espace de travail.
pub const MANIFEST_FILE: &str = "w2a-reconstruct.json";
/// Consignes pour l'agent (ou l'humain) qui reconstruit le code.
pub const BRIEF_FILE: &str = "RECONSTRUCTION.md";
/// Dossier du code reconstruit, relatif à l'espace de travail.
pub const SOURCE_DIR: &str = "src";
/// Dossier de travail vide dans lequel les binaires sont lancés sur l'hôte.
pub const RUN_DIR: &str = ".w2a-run";
/// Version de REA citée dans les commandes de diagnostic.
pub const REA_PACKAGE: &str = "rea-agents";

// ───────────────────────────── Outils de rétro-ingénierie ─────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RevToolKind {
    /// CLI `rea` (paquet npm `rea-agents`).
    ReaCli,
    /// REA déclaré comme serveur MCP dans un client d'agent connu.
    ReaMcp,
    Ghidra,
    /// Java, requis par Ghidra.
    Java,
    Ida,
    /// Kuna, via `REA_KUNA_COMMAND`.
    Kuna,
}

impl RevToolKind {
    pub fn label(self) -> &'static str {
        match self {
            RevToolKind::ReaCli => "REA (CLI rea)",
            RevToolKind::ReaMcp => "REA (serveur MCP déclaré)",
            RevToolKind::Ghidra => "Ghidra",
            RevToolKind::Java => "Java (pour Ghidra)",
            RevToolKind::Ida => "IDA",
            RevToolKind::Kuna => "Kuna",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevTool {
    pub kind: RevToolKind,
    pub found: bool,
    /// Chemin de l'outil ou du fichier de configuration qui le déclare.
    pub location: Option<String>,
}

/// REA est-il utilisable pour décompiler un binaire natif ?
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReaReadiness {
    /// Vrai si REA et au moins un moteur natif (Ghidra + Java, IDA ou Kuna) sont présents.
    pub ready: bool,
    /// Moteurs natifs utilisables, dans l'ordre de préférence.
    pub engines: Vec<String>,
    pub tools: Vec<RevTool>,
    /// Ce qui manque, avec la façon de l'obtenir.
    pub missing: Vec<String>,
    pub notes: Vec<String>,
}

/// Règle de disponibilité. La détection elle-même (PATH, variables, fichiers de
/// configuration) est faite par l'infrastructure.
pub fn readiness(tools: Vec<RevTool>) -> ReaReadiness {
    let has = |k: RevToolKind| tools.iter().any(|t| t.kind == k && t.found);
    let mut engines = Vec::new();
    if has(RevToolKind::Ghidra) && has(RevToolKind::Java) {
        engines.push("ghidra".to_string());
    }
    if has(RevToolKind::Ida) {
        engines.push("ida".to_string());
    }
    if has(RevToolKind::Kuna) {
        engines.push("kuna".to_string());
    }

    let mut missing = Vec::new();
    if !has(RevToolKind::ReaCli) {
        missing.push(format!(
            "REA : `npm install -g {REA_PACKAGE}` (ou `npx -y {REA_PACKAGE}`), puis `rea doctor`."
        ));
    }
    if engines.is_empty() {
        let detail = if has(RevToolKind::Ghidra) && !has(RevToolKind::Java) {
            "Ghidra est présent mais Java est introuvable (JAVA_HOME ou PATH)."
        } else {
            "aucun moteur natif : Ghidra (GHIDRA_INSTALL_DIR + Java), IDA (PATH ou IDADIR) ou Kuna (REA_KUNA_COMMAND)."
        };
        missing.push(format!("Moteur de décompilation : {detail}"));
    }

    let mut notes = Vec::new();
    if has(RevToolKind::ReaCli) && !has(RevToolKind::ReaMcp) {
        notes.push(
            "REA n'est déclaré dans aucun client MCP connu : l'agent devra passer par le CLI \
      `rea`, ou déclarer le serveur (`rea setup --client <client> --dry-run`)."
                .into(),
        );
    }
    notes.push(
        "Après une installation ou une déclaration MCP, redémarrer le client d'agent pour que \
         les outils REA apparaissent."
            .into(),
    );

    ReaReadiness {
        ready: has(RevToolKind::ReaCli) && !engines.is_empty(),
        engines,
        tools,
        missing,
        notes,
    }
}

// ───────────────────────────── Binaire d'origine ─────────────────────────────

/// Signature PE : « MZ », puis « PE\0\0 » à l'offset lu en 0x3C.
pub fn is_pe_image(bytes: &[u8]) -> bool {
    if bytes.len() < 0x40 || &bytes[..2] != b"MZ" {
        return false;
    }
    let off = u32::from_le_bytes([bytes[0x3C], bytes[0x3D], bytes[0x3E], bytes[0x3F]]) as usize;
    bytes
        .get(off..off.saturating_add(4))
        .is_some_and(|s| s == b"PE\0\0")
}

/// Sous-système PE (2 = GUI, 3 = console), si l'en-tête optionnel est lisible.
pub fn pe_subsystem(bytes: &[u8]) -> Option<u16> {
    if !is_pe_image(bytes) {
        return None;
    }
    let off = u32::from_le_bytes([bytes[0x3C], bytes[0x3D], bytes[0x3E], bytes[0x3F]]) as usize;
    // Signature (4) + en-tête COFF (20) ; Subsystem est à l'offset 68 de l'en-tête optionnel,
    // en PE32 comme en PE32+.
    let at = off.checked_add(4 + 20 + 68)?;
    let b = bytes.get(at..at + 2)?;
    Some(u16::from_le_bytes([b[0], b[1]]))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OriginalBinary {
    pub file_name: String,
    /// Chemin absolu du binaire au moment de l'initialisation (jamais modifié).
    pub path: String,
    pub sha256: String,
    pub size: u64,
    /// 2 = GUI, 3 = console.
    pub subsystem: Option<u16>,
}

// ───────────────────────────── Cas de référence ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferenceCase {
    pub name: String,
    pub args: Vec<String>,
    /// Entrée standard fournie au programme.
    pub stdin: String,
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
    pub captured_at_unix: u64,
}

/// Nom de cas : 1 à 48 caractères `[A-Za-z0-9_-]` (sert aussi de nom de fichier).
pub fn validate_case_name(name: &str) -> Result<()> {
    let ok = !name.is_empty()
        && name.len() <= 48
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if ok {
        Ok(())
    } else {
        Err(W2aError::InvalidPlan(format!(
            "nom de cas invalide « {name} » : 1 à 48 caractères parmi A-Z a-z 0-9 _ -"
        )))
    }
}

// ───────────────────────────── Manifeste ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconstructionManifest {
    pub schema_version: String,
    pub original: OriginalBinary,
    pub created_at_unix: u64,
    /// État de REA au moment de l'initialisation.
    pub readiness: ReaReadiness,
    pub source_dir: String,
    pub cases: Vec<ReferenceCase>,
}

impl ReconstructionManifest {
    pub fn new(original: OriginalBinary, readiness: ReaReadiness, now: u64) -> Self {
        ReconstructionManifest {
            schema_version: RECONSTRUCT_SCHEMA_VERSION.into(),
            original,
            created_at_unix: now,
            readiness,
            source_dir: SOURCE_DIR.into(),
            cases: Vec::new(),
        }
    }

    /// Ajoute un cas, ou remplace celui de même nom.
    pub fn upsert_case(&mut self, case: ReferenceCase) {
        match self.cases.iter_mut().find(|c| c.name == case.name) {
            Some(slot) => *slot = case,
            None => self.cases.push(case),
        }
    }

    pub fn case(&self, name: &str) -> Result<&ReferenceCase> {
        self.cases
            .iter()
            .find(|c| c.name == name)
            .ok_or_else(|| W2aError::NotFound {
                what: "reference case".into(),
                id: name.into(),
            })
    }
}

// ───────────────────────────── Comparaison ─────────────────────────────

/// Lignes normalisées : fins de ligne unifiées, espaces de fin retirés, lignes
/// vides finales supprimées. Windows (`\r\n`) et Android (`\n`) deviennent comparables.
pub fn normalize_lines(text: &str) -> Vec<String> {
    let unified = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = unified.lines().map(|l| l.trim_end().to_string()).collect();
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompareMode {
    /// Sortie standard identique ligne à ligne (programme lancé sur l'hôte).
    Exact,
    /// Toutes les lignes non vides attendues apparaissent dans l'ordre dans la
    /// transcription du terminal Android (qui contient aussi l'écho des saisies).
    InOrder,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mismatch {
    /// Numéro de ligne attendue (à partir de 1).
    pub line: usize,
    pub expected: String,
    pub actual: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaseComparison {
    pub name: String,
    pub mode: CompareMode,
    pub ok: bool,
    pub output_ok: bool,
    pub exit_expected: Option<i32>,
    pub exit_actual: Option<i32>,
    pub exit_ok: bool,
    pub first_mismatch: Option<Mismatch>,
}

fn exit_matches(expected: Option<i32>, actual: Option<i32>) -> bool {
    // Code inconnu d'un côté (programme tué, transcription sans code) : on ne conclut pas
    // à une différence, la sortie reste le critère principal.
    match (expected, actual) {
        (Some(e), Some(a)) => e == a,
        _ => true,
    }
}

/// Programme reconstruit lancé sur l'hôte : sortie standard identique.
pub fn compare_exact(case: &ReferenceCase, stdout: &str, exit_code: Option<i32>) -> CaseComparison {
    let want = normalize_lines(&case.stdout);
    let got = normalize_lines(stdout);
    let first_mismatch = (0..want.len().max(got.len()))
        .find(|&i| want.get(i) != got.get(i))
        .map(|i| Mismatch {
            line: i + 1,
            expected: want
                .get(i)
                .cloned()
                .unwrap_or_else(|| "<fin de sortie>".into()),
            actual: got.get(i).cloned(),
        });
    finish(case, CompareMode::Exact, first_mismatch, exit_code)
}

/// Transcription Android : lignes attendues présentes dans l'ordre.
pub fn compare_in_order(
    case: &ReferenceCase,
    transcript: &[String],
    exit_code: Option<i32>,
) -> CaseComparison {
    let got: Vec<String> = transcript
        .iter()
        .map(|l| l.trim_end().to_string())
        .collect();
    let mut pos = 0;
    let mut first_mismatch = None;
    for (i, line) in normalize_lines(&case.stdout).iter().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        match got[pos..].iter().position(|g| g.contains(line.trim())) {
            Some(k) => pos += k + 1,
            None => {
                first_mismatch = Some(Mismatch {
                    line: i + 1,
                    expected: line.clone(),
                    actual: None,
                });
                break;
            }
        }
    }
    finish(case, CompareMode::InOrder, first_mismatch, exit_code)
}

fn finish(
    case: &ReferenceCase,
    mode: CompareMode,
    first_mismatch: Option<Mismatch>,
    exit_code: Option<i32>,
) -> CaseComparison {
    let output_ok = first_mismatch.is_none();
    let exit_ok = exit_matches(case.exit_code, exit_code);
    CaseComparison {
        name: case.name.clone(),
        mode,
        ok: output_ok && exit_ok,
        output_ok,
        exit_expected: case.exit_code,
        exit_actual: exit_code,
        exit_ok,
        first_mismatch,
    }
}

/// Actions `--keys` qui rejouent l'entrée standard d'un cas dans le terminal
/// Android. `None` si l'entrée contient des caractères que `verify` refuserait.
pub fn keys_for_stdin(stdin: &str) -> Option<Vec<String>> {
    let mut keys = vec!["WAIT:3000".to_string()];
    for line in normalize_lines(stdin) {
        if !line.is_empty() {
            let simple = line
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || " ._-+/=:@".contains(c));
            if !simple {
                return None;
            }
            keys.push(line);
        }
        keys.push("ENTER".into());
        keys.push("WAIT:500".into());
    }
    Some(keys)
}

// ───────────────────────────── Consignes ─────────────────────────────

/// Contenu de `RECONSTRUCTION.md`, lu par l'agent qui reconstruit le code.
pub fn brief_markdown(m: &ReconstructionManifest, workspace: &str) -> String {
    let o = &m.original;
    let r = &m.readiness;
    let mut s = String::new();
    s.push_str(&format!("# Reconstruction de `{}`\n\n", o.file_name));
    s.push_str(&format!(
        "- Binaire d'origine : `{}` (SHA-256 `{}`, {} octets)\n",
        o.path, o.sha256, o.size
    ));
    s.push_str(&format!(
        "- Sous-système : {}\n",
        match o.subsystem {
            Some(3) => "console".to_string(),
            Some(2) => "GUI (hors périmètre de l'étape 1)".to_string(),
            Some(n) => format!("{n}"),
            None => "inconnu".to_string(),
        }
    ));
    s.push_str(&format!(
        "- REA : {}{}\n\n",
        if r.ready { "prêt" } else { "incomplet" },
        if r.engines.is_empty() {
            String::new()
        } else {
            format!(" (moteurs : {})", r.engines.join(", "))
        }
    ));
    for miss in &r.missing {
        s.push_str(&format!("  - manque : {miss}\n"));
    }

    s.push_str(
        "\n## Cadre légal\n\n\
  Ne reconstruire que des logiciels dont vous détenez les droits, ou dans les limites \
         de leur licence et de la loi (en UE : directive 2009/24/CE, art. 5 et 6). Ne pas \
  contourner de protection anti-copie ni de licence.\n\n\
  ## Démarche\n\n\
         1. **Cas de référence** (avant tout) : lancer le binaire d'origine sur ce PC avec des \
         entrées représentatives de chaque fonctionnalité. C'est un programme réel exécuté sans \
         bac à sable : seulement pour un binaire de confiance.\n\n\
  ```powershell\n",
    );
    s.push_str(&format!(
        "w2a reconstruct capture \"{workspace}\" --name aide --arg --help --allow-host-run\n\
         w2a reconstruct capture \"{workspace}\" --name calcul --stdin \"2+3\" --allow-host-run\n"
    ));
    s.push_str(
        "```\n\n\
         2. **Analyse avec REA** (skill reverse-engineer-anything) : `open_binary` sur le \
  binaire d'origine, `binary_overview`, imports et chaînes, puis `analyze_function` et \
  pseudocode depuis le point d'entrée (`main`/`wmain` atteint via le CRT). Noter les \
         Evidence IDs dans `EVIDENCE.md` et séparer observations, inférences et inconnues.\n\
         3. **Code portable** dans `src/` : C11 + POSIX, sans `windows.h`. Correspondances \
  usuelles : `GetStdHandle`/`WriteConsole` → `stdio` ; `GetTickCount64` → \
  `clock_gettime` ; `Sleep` → `nanosleep` ; `CreateFile`/`ReadFile` → `fopen`/`fread` ; \
         `WSA*`/WinSock → sockets POSIX ; registre → fichier de configuration ; \
         `SetConsoleTextAttribute` → séquences ANSI. Ne rien inventer : une fonction non \
         comprise reste signalée comme inconnue.\n\
         4. **Équivalence sur l'hôte** : compiler `src/` pour Windows (clang ou gcc), puis \
  comparer à chaque cas de référence jusqu'à zéro écart.\n\n\
         ```powershell\n\
         clang -std=c11 -O2 src/*.c -o candidate.exe   # ou gcc\n\
  # ou MSVC, depuis un « Developer PowerShell for VS » :\n\
  cl /std:c11 /O2 /utf-8 src\\*.c /Fe:candidate.exe\n",
    );
    s.push_str(&format!(
        "w2a reconstruct compare \"{workspace}\" --candidate candidate.exe --allow-host-run\n"
    ));
    s.push_str(
        "```\n\n\
         5. **Android** : `w2a inspect`, `w2a plan --yes`, `w2a build`, puis pour chaque cas \
         `w2a verify --reference-case <nom>` (les `--keys` suggérés par \
         `w2a reconstruct status` rejouent l'entrée standard). Un cas avec des arguments \
         demande un plan avec les mêmes `--arg`.\n\n\
  ## Cas capturés\n\n",
    );
    if m.cases.is_empty() {
        s.push_str("Aucun pour l'instant.\n");
    }
    for c in &m.cases {
        s.push_str(&format!(
            "- `{}` : arguments {:?}, entrée {} octet(s), sortie {} ligne(s), code {:?}\n",
            c.name,
            c.args,
            c.stdin.len(),
            normalize_lines(&c.stdout).len(),
            c.exit_code
        ));
    }
    s.push_str(
        "\n## Limite\n\nL'équivalence n'est prouvée que pour les cas capturés. Chaque \
  fonctionnalité doit avoir au moins un cas.\n",
    );
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(kind: RevToolKind, found: bool) -> RevTool {
        RevTool {
            kind,
            found,
            location: None,
        }
    }

    fn case(stdout: &str, exit: Option<i32>) -> ReferenceCase {
        ReferenceCase {
            name: "c".into(),
            args: vec![],
            stdin: String::new(),
            stdout: stdout.into(),
            stderr: String::new(),
            exit_code: exit,
            captured_at_unix: 0,
        }
    }

    #[test]
    fn readiness_needs_cli_and_engine() {
        let r = readiness(vec![
            tool(RevToolKind::ReaCli, true),
            tool(RevToolKind::Ghidra, true),
            tool(RevToolKind::Java, true),
        ]);
        assert!(r.ready);
        assert_eq!(r.engines, ["ghidra"]);

        let r = readiness(vec![
            tool(RevToolKind::ReaCli, true),
            tool(RevToolKind::Ghidra, true),
            tool(RevToolKind::Java, false),
        ]);
        assert!(!r.ready);
        assert!(r.missing[0].contains("Java"));

        let r = readiness(vec![tool(RevToolKind::Kuna, true)]);
        assert!(!r.ready);
        assert!(r.missing[0].contains("npm install"));
    }

    #[test]
    fn pe_detection() {
        let mut b = vec![0u8; 0x200];
        b[0] = b'M';
        b[1] = b'Z';
        b[0x3C] = 0x80;
        b[0x80..0x84].copy_from_slice(b"PE\0\0");
        b[0x80 + 4 + 20 + 68] = 3;
        assert!(is_pe_image(&b));
        assert_eq!(pe_subsystem(&b), Some(3));
        assert!(!is_pe_image(b"MZ"));
        b[0x3C] = 0xF0;
        b[0x3D] = 0xFF;
        assert!(!is_pe_image(&b));
    }

    #[test]
    fn case_names() {
        assert!(validate_case_name("aide_1-x").is_ok());
        assert!(validate_case_name("").is_err());
        assert!(validate_case_name("../x").is_err());
    }

    #[test]
    fn exact_ignores_line_endings() {
        let c = case("a\r\nb  \r\n\r\n", Some(0));
        assert!(compare_exact(&c, "a\nb\n", Some(0)).ok);
        let r = compare_exact(&c, "a\nc\n", Some(0));
        assert!(!r.ok);
        assert_eq!(r.first_mismatch.unwrap().line, 2);
        assert!(!compare_exact(&c, "a\nb\n", Some(1)).ok);
        assert!(compare_exact(&c, "a\nb\n", None).ok);
    }

    #[test]
    fn in_order_tolerates_echo() {
        let c = case("Nombre ?\r\nRésultat : 5\r\n", None);
        let t: Vec<String> = ["$ prog", "Nombre ? 2+3", "Résultat : 5", ""]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert!(compare_in_order(&c, &t, Some(0)).ok);
        let t2: Vec<String> = vec!["Résultat : 5".into(), "Nombre ?".into()];
        assert!(!compare_in_order(&c, &t2, None).ok);
    }

    #[test]
    fn upsert_replaces() {
        let o = OriginalBinary {
            file_name: "a.exe".into(),
            path: "C:/a.exe".into(),
            sha256: "00".into(),
            size: 1,
            subsystem: Some(3),
        };
        let mut m = ReconstructionManifest::new(o, readiness(vec![]), 0);
        m.upsert_case(case("1", None));
        m.upsert_case(case("2", None));
        assert_eq!(m.cases.len(), 1);
        assert_eq!(m.case("c").unwrap().stdout, "2");
        assert!(m.case("x").is_err());
    }

    #[test]
    fn stdin_keys() {
        assert_eq!(
            keys_for_stdin("2+3\r\n").unwrap(),
            ["WAIT:3000", "2+3", "ENTER", "WAIT:500"]
        );
        assert!(keys_for_stdin("a,b").is_none());
    }
}
