//! Where Chit keeps its file. Everything lives in one JSON file, `chit.json`,
//! in a data folder you choose (Documents/Chit by default). Each save writes a
//! new file and renames it over the old one, after copying the old one to
//! `chit.json.bak`.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::Data;

pub const FILE: &str = "chit.json";

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Config {
    pub data_dir: String,
}

fn config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("Chit").join("config.json"))
}

pub fn load_config() -> Config {
    config_path()
        .and_then(|p| fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn save_config(c: &Config) -> Result<(), String> {
    let p = config_path().ok_or("No settings folder on this system.")?;
    if let Some(dir) = p.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_vec_pretty(c).map_err(|e| e.to_string())?;
    fs::write(&p, json).map_err(|e| e.to_string())
}

pub fn default_data_dir() -> PathBuf {
    dirs::document_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Chit")
}

pub fn data_dir(c: &Config) -> PathBuf {
    // For trying things out without touching the real file.
    if let Some(d) = std::env::var_os("CHIT_DATA_DIR") {
        return PathBuf::from(d);
    }
    if c.data_dir.trim().is_empty() {
        default_data_dir()
    } else {
        PathBuf::from(c.data_dir.trim())
    }
}

/// Loads the data file. A missing file is an empty start; a broken one is an
/// error, so nothing overwrites it by accident.
pub fn load(dir: &Path) -> Result<Data, String> {
    let path = dir.join(FILE);
    match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| format!("{} could not be read: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Data::default()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

pub fn save(dir: &Path, data: &Data) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(FILE);
    let tmp = dir.join(format!(".{FILE}.tmp"));
    let json = serde_json::to_vec_pretty(data).map_err(|e| e.to_string())?;
    {
        let mut f = fs::File::create(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
        f.write_all(&json).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
    }
    if path.exists() {
        let _ = fs::copy(&path, dir.join(format!("{FILE}.bak")));
    }
    fs::rename(&tmp, &path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The folder an identity's PDFs go in.
pub fn pdf_dir(data_dir: &Path, folder: &str) -> PathBuf {
    if folder.trim().is_empty() {
        data_dir.join("Invoices")
    } else {
        PathBuf::from(folder.trim())
    }
}

/// `dir/name.pdf`, or `dir/name (2).pdf` and so on if that is taken by a
/// file other than `keep`.
pub fn free_pdf_path(dir: &Path, name: &str, keep: Option<&Path>) -> PathBuf {
    let mut n = 1;
    loop {
        let file = if n == 1 {
            format!("{name}.pdf")
        } else {
            format!("{name} ({n}).pdf")
        };
        let p = dir.join(file);
        if !p.exists() || keep == Some(p.as_path()) {
            return p;
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_and_load() {
        let dir = std::env::temp_dir().join(format!("chit-store-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(load(&dir).unwrap(), Data::default());
        let mut data = Data::default();
        let id = data.new_id();
        data.clients.push(crate::model::Client {
            id,
            name: "Someone".into(),
            ..Default::default()
        });
        save(&dir, &data).unwrap();
        save(&dir, &data).unwrap();
        assert!(dir.join("chit.json.bak").exists());
        assert_eq!(load(&dir).unwrap(), data);
        fs::write(dir.join(FILE), b"{ broken").unwrap();
        assert!(load(&dir).is_err());

        fs::write(dir.join("a.pdf"), b"x").unwrap();
        assert_eq!(free_pdf_path(&dir, "a", None), dir.join("a (2).pdf"));
        assert_eq!(
            free_pdf_path(&dir, "a", Some(&dir.join("a.pdf"))),
            dir.join("a.pdf")
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
