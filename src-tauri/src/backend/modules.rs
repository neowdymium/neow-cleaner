//! Block: Encrypted module container
//!
//! Neow Cleaner ships as a modular portable application: the executable is
//! self-sufficient, and optional *modules* can be dropped next to it to
//! extend the cleaner with additional categories.
//!
//! A module pack is a single file — `modules/modules.dat` — that holds a
//! JSON document encrypted with **AES-256-GCM**. The application decrypts it
//! at start-up and merges the modules it describes into the cleaner.
//!
//! Container format
//! ----------------
//! ```text
//! magic  : "NEOWMOD1"           (8 bytes)
//! nonce  : 12 bytes              (AES-GCM nonce)
//! payload: ciphertext || tag     (AES-256-GCM, 16 byte tag)
//! ```
//!
//! Key handling
//! ------------
//! The key is derived at build time from a build secret and the application
//! identity, so the pack can only be opened by the build that produced it.
//! The secret is embedded in the executable, which means the scheme
//! protects the module pack from casual inspection — it is *not* a secret
//! that can be kept from a user who owns the binary.

use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Magic marker at the start of every module pack.
const MAGIC: &[u8; 8] = b"NEOWMOD1";

/// Size of the AES-GCM authentication tag.
const TAG_LEN: usize = 16;

/// Build secret. Overridden at build time through `NEOW_MODULE_SECRET`.
#[cfg(not(windows))]
const BUILD_SECRET: &str = "neow-cleaner-module-secret-v1";

/// Build secret. Overridden at build time through `NEOW_MODULE_SECRET`.
#[cfg(windows)]
const BUILD_SECRET: &str = match option_env!("NEOW_MODULE_SECRET") {
    Some(secret) => secret,
    None => "neow-cleaner-module-secret-v1",
};

// ---------------------------------------------------------------------------
// Module description
// ---------------------------------------------------------------------------

/// One cleanable location contributed by a module pack.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CleanModule {
    /// Identifier used by the frontend, e.g. `module_windows_old`.
    pub id: String,
    /// Display label.
    pub label: String,
    /// Path templates the module covers (`%VAR%` placeholders are expanded).
    pub paths: Vec<String>,
}

/// A decrypted module pack.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct ModulePack {
    /// Name of the pack, shown in the About section.
    #[serde(default)]
    pub name: String,
    /// Version of the pack.
    #[serde(default)]
    pub version: String,
    /// Extra cleaning categories.
    #[serde(default)]
    pub cleaners: Vec<CleanModule>,
}

// ---------------------------------------------------------------------------
// Container
// ---------------------------------------------------------------------------

/// Encrypt a module pack into the container format.
pub fn seal(pack: &ModulePack) -> Result<Vec<u8>, String> {
    let plaintext =
        serde_json::to_vec(pack).map_err(|e| format!("could not serialise the module pack: {e}"))?;

    let key_bytes = derive_key();
    let unbound = UnboundKey::new(&AES_256_GCM, &key_bytes)
        .map_err(|_| "could not initialise the AES-256-GCM key".to_string())?;
    let key = LessSafeKey::new(unbound);

    let nonce_bytes = random_nonce();
    let nonce = Nonce::assume_unique_for_key(nonce_bytes);

    let mut out = Vec::with_capacity(MAGIC.len() + NONCE_LEN + plaintext.len() + TAG_LEN);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(nonce_bytes.as_ref());

    let mut buffer = plaintext;
    key.seal_in_place_append_tag(nonce, Aad::empty(), &mut buffer)
        .map_err(|_| "could not encrypt the module pack".to_string())?;
    out.extend_from_slice(&buffer);
    Ok(out)
}

/// Decrypt a module pack from the container format.
pub fn open(data: &[u8]) -> Result<ModulePack, String> {
    if data.len() < MAGIC.len() + NONCE_LEN + TAG_LEN {
        return Err("the module pack is truncated".to_string());
    }
    if &data[..MAGIC.len()] != MAGIC {
        return Err("the module pack has an unknown format".to_string());
    }

    let nonce_bytes: [u8; NONCE_LEN] = data[MAGIC.len()..MAGIC.len() + NONCE_LEN]
        .try_into()
        .map_err(|_| "invalid nonce".to_string())?;
    let ciphertext = &data[MAGIC.len() + NONCE_LEN..];

    let key_bytes = derive_key();
    let unbound = UnboundKey::new(&AES_256_GCM, &key_bytes)
        .map_err(|_| "could not initialise the AES-256-GCM key".to_string())?;
    let key = LessSafeKey::new(unbound);
    let nonce = Nonce::assume_unique_for_key(nonce_bytes);

    let mut buffer = ciphertext.to_vec();
    let plaintext = key
        .open_in_place(nonce, Aad::empty(), &mut buffer)
        .map_err(|_| "the module pack could not be decrypted".to_string())?;

    serde_json::from_slice(plaintext)
        .map_err(|e| format!("the module pack is not valid JSON: {e}"))
}

/// Derive the 256 bit key from the build secret and the application identity.
fn derive_key() -> [u8; 32] {
    use ring::digest::{digest, SHA256};
    let material = format!("{BUILD_SECRET}|neow-cleaner|4.1.0.1");
    let hash = digest(&SHA256, material.as_bytes());
    let mut key = [0u8; 32];
    key.copy_from_slice(hash.as_ref());
    key
}

/// A fresh random nonce.
fn random_nonce() -> [u8; NONCE_LEN] {
    let mut nonce = [0u8; NONCE_LEN];
    let rng = SystemRandom::new();
    rng.fill(&mut nonce).expect("the system random source is unavailable");
    nonce
}

// ---------------------------------------------------------------------------
// Discovery
// ---------------------------------------------------------------------------

/// Directory that holds the module packs, relative to the executable.
const MODULE_DIR: &str = "modules";

/// Name of the module pack file.
const MODULE_FILE: &str = "modules.dat";

/// The module pack that ships next to the executable, if there is one.
pub fn installed_pack() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let path = dir.join(MODULE_DIR).join(MODULE_FILE);
    if path.is_file() {
        Some(path)
    } else {
        None
    }
}

/// Load and decrypt the installed module pack.
pub fn load_installed() -> Option<ModulePack> {
    let path = installed_pack()?;
    let data = std::fs::read(&path).ok()?;
    open(&data).ok()
}

/// Write an encrypted pack next to the executable (used by the packaging
/// tooling and by the tests).
pub fn write_pack(directory: &Path, pack: &ModulePack) -> Result<PathBuf, String> {
    let module_dir = directory.join(MODULE_DIR);
    std::fs::create_dir_all(&module_dir)
        .map_err(|e| format!("could not create {}: {e}", module_dir.display()))?;
    let path = module_dir.join(MODULE_FILE);
    let data = seal(pack)?;
    std::fs::write(&path, data).map_err(|e| format!("could not write {}: {e}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_pack() -> ModulePack {
        ModulePack {
            name: "Test Pack".to_string(),
            version: "1.0.0".to_string(),
            cleaners: vec![CleanModule {
                id: "module_windows_old".to_string(),
                label: "Windows.old".to_string(),
                paths: vec!["C:\\Windows.old".to_string()],
            }],
        }
    }

    #[test]
    fn pack_round_trips() {
        let sealed = seal(&sample_pack()).expect("seal");
        assert_eq!(&sealed[..8], MAGIC);
        let opened = open(&sealed).expect("open");
        assert_eq!(opened.name, "Test Pack");
        assert_eq!(opened.cleaners.len(), 1);
        assert_eq!(opened.cleaners[0].id, "module_windows_old");
    }

    #[test]
    fn ciphertext_does_not_leak_the_plaintext() {
        let sealed = seal(&sample_pack()).expect("seal");
        let text = String::from_utf8_lossy(&sealed);
        assert!(!text.contains("Test Pack"));
        assert!(!text.contains("module_windows_old"));
    }

    #[test]
    fn tampered_payload_is_rejected() {
        let mut sealed = seal(&sample_pack()).expect("seal");
        let last = sealed.len() - 1;
        sealed[last] ^= 0xff;
        assert!(open(&sealed).is_err());
    }

    #[test]
    fn foreign_container_is_rejected() {
        assert!(open(b"not a module pack at all, really not").is_err());
    }
}
