use gost_solidcraft::profile::settings;
use std::path::Path;

#[test]
fn committed_profile_is_up_to_date() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates/profile-gost.json");
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    let saved: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    assert_eq!(saved, settings(), "{}", file.display());
}
