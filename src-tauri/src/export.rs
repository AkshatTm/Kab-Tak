use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Manager};

fn write_new(folder: &Path, format: &str, stamp: u64, bytes: &[u8]) -> Result<PathBuf, String> {
  let name = match format {
    "json" => format!("kabtak-export-{stamp}.json"),
    "csv" => format!("kabtak-export-csv-{stamp}.zip"),
    _ => return Err(format!("unknown export format {format}")),
  };
  let path = folder.join(name);
  std::fs::File::create_new(&path)
    .and_then(|mut file| file.write_all(bytes))
    .map_err(|error| error.to_string())?;
  Ok(path)
}

#[tauri::command]
pub fn save_export(app: AppHandle, format: String, bytes: Vec<u8>) -> Result<String, String> {
  let folder = app.path().download_dir().map_err(|error| error.to_string())?;
  let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
  write_new(&folder, &format, stamp, &bytes).map(|path| path.display().to_string())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn writes_a_new_file_and_never_overwrites() {
    let folder = std::env::temp_dir().join(format!("kabtak-export-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = write_new(&folder, "csv", 1, b"abc").unwrap();
    assert!(path.ends_with("kabtak-export-csv-1.zip"));
    assert_eq!(std::fs::read(&path).unwrap(), b"abc");
    assert!(write_new(&folder, "csv", 1, b"other").is_err());
    assert!(write_new(&folder, "../x", 2, b"abc").is_err());
    std::fs::remove_dir_all(&folder).unwrap();
  }
}
