//! Empreinte des sources : SHA-256 sur (chemin, taille, contenu) de chaque fichier, dans
//! l'ordre trié du parcours. Sert à deux choses :
//! - lier un plan à l'état exact des sources inspectées (précondition du build) ;
//! - prouver que le build n'a pas modifié les sources (invariant : avant == après).

use sha2::{Digest, Sha256};

pub struct Fingerprinter {
    hasher: Sha256,
    files: usize,
}

impl Default for Fingerprinter {
    fn default() -> Self {
        Self::new()
    }
}

impl Fingerprinter {
    pub fn new() -> Self {
        Fingerprinter {
            hasher: Sha256::new(),
            files: 0,
        }
    }

    /// `content = None` pour un fichier trop gros ou illisible : seuls chemin et taille
    /// comptent alors (limite documentée dans le rapport).
    pub fn add(&mut self, rel: &str, size: u64, content: Option<&[u8]>) {
        self.files += 1;
        self.hasher.update(rel.as_bytes());
        self.hasher.update([0u8]);
        self.hasher.update(size.to_le_bytes());
        match content {
            Some(c) => {
                self.hasher.update([1u8]);
                self.hasher.update(Sha256::digest(c));
            }
            None => self.hasher.update([2u8]),
        }
    }

    pub fn files(&self) -> usize {
        self.files
    }

    pub fn finish(self) -> String {
        format!("sha256:{}", hex(&self.hasher.finalize()))
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex(bytes: &[u8]) -> String {
    const H: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(H[(b >> 4) as usize] as char);
        s.push(H[(b & 15) as usize] as char);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fp(files: &[(&str, &[u8])]) -> String {
        let mut f = Fingerprinter::new();
        for (rel, c) in files {
            f.add(rel, c.len() as u64, Some(c));
        }
        f.finish()
    }

    #[test]
    fn one_byte_changes_the_fingerprint() {
        let a = fp(&[("main.c", b"int main(){}")]);
        let b = fp(&[("main.c", b"int main(){ }")]);
        assert_ne!(a, b);
        assert_eq!(a, fp(&[("main.c", b"int main(){}")]));
        assert!(a.starts_with("sha256:"));
    }

    #[test]
    fn renaming_changes_the_fingerprint() {
        assert_ne!(fp(&[("a.c", b"x")]), fp(&[("b.c", b"x")]));
    }

    #[test]
    fn known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
