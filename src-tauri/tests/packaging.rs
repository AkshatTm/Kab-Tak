use std::path::Path;

fn read(file: &str) -> String {
  let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
  std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{file}: {error}"))
}

fn json(file: &str) -> serde_json::Value {
  serde_json::from_str(&read(file)).unwrap()
}

#[test]
fn a_bare_build_makes_no_installer() {
  let bundle = &json("tauri.conf.json")["bundle"];
  assert_eq!(bundle["active"], false);
  assert_eq!(bundle["targets"], serde_json::json!(["nsis"]));
  assert!(bundle.get("resources").is_none());
}

#[test]
fn the_installer_puts_the_backend_where_the_shell_looks() {
  let bundle = &json("tauri.bundle.conf.json")["bundle"];
  assert_eq!(bundle["active"], true);
  assert_eq!(bundle["resources"]["binaries/kabtak-backend/"], "kabtak-backend/");
  assert!(read("src/backend.rs").contains("\"kabtak-backend/kabtak-backend\""));
  assert_eq!(bundle["windows"]["nsis"]["installMode"], "currentUser");
  assert_eq!(bundle["windows"]["nsis"]["installerHooks"], "./windows/hooks.nsh");
}

#[test]
fn install_and_uninstall_close_the_app_before_the_backend() {
  let hooks = read("windows/hooks.nsh");
  for name in ["NSIS_HOOK_PREINSTALL", "NSIS_HOOK_PREUNINSTALL"] {
    let from = hooks.find(&format!("!macro {name}")).expect(name);
    let body = &hooks[from..from + hooks[from..].find("!macroend").expect(name)];
    assert!(body.contains("!insertmacro KABTAK_CLOSE"), "{name}");
  }
  let close = &hooks[hooks.find("!macro KABTAK_CLOSE").expect("KABTAK_CLOSE")..];
  let app = close.find("CheckIfAppIsRunning").expect("closes the app");
  let wait = close.find("Sleep").expect("waits");
  let backend = close
    .find(r#""$SYSDIR\taskkill.exe" /F /IM kabtak-backend.exe"#)
    .expect("kills the backend with the system taskkill");
  assert!(app < wait && wait < backend);
}
