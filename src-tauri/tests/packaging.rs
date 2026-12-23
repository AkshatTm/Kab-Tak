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
fn the_installer_ships_the_app_alone() {
  let bundle = &json("tauri.bundle.conf.json")["bundle"];
  assert_eq!(bundle["active"], true);
  assert!(bundle.get("resources").is_none());
  assert_eq!(bundle["windows"]["nsis"]["installMode"], "currentUser");
  assert_eq!(bundle["windows"]["nsis"]["installerHooks"], "./windows/hooks.nsh");
}

#[test]
fn an_upgrade_removes_only_the_old_backend_folder() {
  let hooks = read("windows/hooks.nsh");
  let from = hooks.find("!macro NSIS_HOOK_PREINSTALL").expect("preinstall");
  let body = &hooks[from..from + hooks[from..].find("!macroend").expect("end")];
  let close = body.find("!insertmacro KABTAK_CLOSE").expect("closes first");
  let remove = body.find(r#"RMDir /r "$INSTDIR\kabtak-backend""#).expect("removes the folder");
  assert!(close < remove);
  assert_eq!(hooks.matches("RMDir").count(), 1);
  assert!(!hooks.contains("APPDATA"));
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

#[test]
fn the_updater_reads_the_latest_github_release_and_checks_signatures() {
  let updater = &json("tauri.conf.json")["plugins"]["updater"];
  assert_eq!(
    updater["endpoints"],
    serde_json::json!(["https://github.com/AkshatTm/Kab-Tak/releases/latest/download/latest.json"])
  );
  assert!(updater["pubkey"].as_str().unwrap().len() > 40);
}

#[test]
fn only_the_release_build_needs_the_signing_key() {
  for ordinary in ["tauri.conf.json", "tauri.bundle.conf.json"] {
    assert!(json(ordinary)["bundle"]["createUpdaterArtifacts"].is_null());
  }
  assert_eq!(json("tauri.release.conf.json")["bundle"]["createUpdaterArtifacts"], true);
}
