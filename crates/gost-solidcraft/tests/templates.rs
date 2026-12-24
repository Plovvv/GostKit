use gost_solidcraft::template::{all, file_name, template};
use std::path::Path;

#[test]
fn committed_templates_are_up_to_date() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates");
    for (paper, kind) in all() {
        let file = folder.join(format!("{}.json", file_name(paper, kind)));
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let saved: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        assert_eq!(
            saved,
            template(paper, kind),
            "{}: cargo run --bin gost-templates -- templates",
            file.display()
        );
    }
}
