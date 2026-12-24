#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Задачи не должны мешать друг другу: номера уникальны, поля заполнены, и две
//! незавершённые задачи не владеют одними и теми же файлами.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

struct Task {
    status: String,
    depends: Vec<String>,
    owns: Vec<String>,
}

fn list(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn tasks() -> BTreeMap<String, Task> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tasks");
    let mut tasks = BTreeMap::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let file = path.file_name().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&path).unwrap();
        let header = text
            .strip_prefix("---")
            .and_then(|t| t.split("\n---").next())
            .unwrap_or_else(|| panic!("{file}: нет шапки"));
        let fields: BTreeMap<&str, &str> = header
            .lines()
            .filter_map(|l| l.split_once(':'))
            .map(|(k, v)| (k.trim(), v.trim()))
            .collect();
        let field = |name: &str| {
            *fields
                .get(name)
                .unwrap_or_else(|| panic!("{file}: нет поля {name}"))
        };
        let id = field("id").to_owned();
        assert!(
            file.starts_with(&format!("{id}-")),
            "{file}: имя не начинается с номера {id}"
        );
        assert!(!field("title").is_empty(), "{file}: пустое название");
        let task = Task {
            status: field("status").to_owned(),
            depends: list(field("depends")),
            owns: list(field("owns")),
        };
        assert!(
            ["open", "taken", "done"].contains(&task.status.as_str()),
            "{file}: неизвестный status"
        );
        assert!(
            tasks.insert(id, task).is_none(),
            "{file}: номер повторяется"
        );
    }
    tasks
}

#[test]
fn tasks_are_well_formed_and_do_not_overlap() {
    let tasks = tasks();
    let known: BTreeSet<&String> = tasks.keys().collect();
    let mut owned: Vec<(&str, &str)> = Vec::new();
    for (id, task) in &tasks {
        for dependency in &task.depends {
            assert!(
                known.contains(dependency),
                "{id}: зависит от несуществующей {dependency}"
            );
        }
        if task.status == "done" {
            continue;
        }
        for path in &task.owns {
            for (other, taken) in &owned {
                let overlap =
                    Path::new(path).starts_with(taken) || Path::new(taken).starts_with(path);
                assert!(!overlap, "задачи {other} и {id} обе владеют {path}");
            }
            owned.push((id, path));
        }
    }
}
