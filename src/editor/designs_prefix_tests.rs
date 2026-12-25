//! Neutral saved-name list tests; no loaded craft or simulation state.
use super::*;
use std::fs;

fn ordered(mut names: Vec<String>) -> Vec<String> {
    names.sort_by_cached_key(|n| n.to_ascii_lowercase());
    names
}

#[test]
fn indexed_prefix_returns_exact_first_linear_match() {
    for count in [0, 1, 63, 64, 65, 256, 4096] {
        let aliases = ["alpha", "ALPHA", "Alpha", "alpha!", "Alpha 2", "ALPHA 2"];
        let names = ordered(
            (0..count)
                .map(|i| {
                    if i < aliases.len() {
                        aliases[i].into()
                    } else {
                        format!("Astral Workshop Orbital Archive record {i:08}")
                    }
                })
                .collect(),
        );
        let mut list = List::new(names, "");
        let mut queries = vec![
            String::new(),
            "!".into(),
            "Zephyr".into(),
            "W".repeat(48),
            "aLpHa".into(),
        ];
        for i in (0..list.names.len()).step_by((count / 64).max(1)) {
            let name = &list.names[i];
            for n in 1..=name.len() {
                queries.push(name[..n].to_ascii_uppercase());
                queries.push(name[..n].to_ascii_lowercase());
            }
        }
        for prefix in queries {
            list.prefix = prefix;
            assert_eq!(
                list.first_prefix_match(),
                list.names.iter().position(|n| list.matches(n)),
                "count={count}, prefix={}",
                list.prefix
            );
        }
    }
}

#[test]
fn indexed_prefix_keeps_selection_scroll_and_edit_guards() {
    let mut names: Vec<_> = (0..96).map(|i| format!("Design {i:04}")).collect();
    names.extend(["zephyr".into(), "Zephyr".into(), "ZEPHYR".into()]);
    let mut list = List::new(ordered(names), "Design 0020");
    assert_eq!(list.selected, 20);
    list.error = Some("old error");
    list.type_prefix(b"zE");
    let selected = list
        .names
        .iter()
        .position(|n| n.eq_ignore_ascii_case("zephyr"))
        .unwrap();
    assert_eq!(list.selected, selected);
    assert_eq!(list.error, None);
    let row = list.scroll.first_row(list.names.len(), ROWS);
    assert!((row..row + ROWS).contains(&selected));
    list.type_prefix(b"x");
    assert_eq!(list.selected, selected);
    assert_eq!(list.scroll.first_row(list.names.len(), ROWS), row);
    assert!(!list.matches(&list.names[selected]));
    list.type_prefix(b"\x08");
    assert!(list.matches(&list.names[selected]));
    for stop in [0, 13, 27] {
        list.type_prefix(&[stop, b'X']);
        assert_eq!(list.prefix, "zE");
        assert_eq!(list.selected, selected);
    }
    list.select(0);
    assert!(list.prefix.is_empty());
    list.type_prefix(&[b'W'; files::MAX_NAME_CHARS + 10]);
    assert_eq!(list.prefix.len(), files::MAX_NAME_CHARS);
    assert_eq!(list.selected, 0);
    list.type_prefix(&[255]);
    assert_eq!(list.prefix.len(), files::MAX_NAME_CHARS);
    let mut empty = List::new(Vec::new(), "");
    empty.type_prefix(b"ze");
    assert_eq!(empty.selected, 0);
    assert_eq!(empty.first_prefix_match(), None);
}

#[test]
fn fresh_name_list_after_reopen_observes_external_file_changes() {
    let dir = std::env::temp_dir().join(format!("astral-prefix-reopen-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let library = files::Library::at(dir.clone());
    for i in 0..70 {
        fs::write(dir.join(format!("Design {i:04}.craft")), b"neutral fixture").unwrap();
    }
    fs::write(dir.join("Zephyr.craft"), b"original bytes").unwrap();
    let mut old = List::new(library.names().unwrap(), "");
    old.type_prefix(b"ze");
    assert_eq!(old.names[old.selected], "Zephyr");
    fs::rename(dir.join("Zephyr.craft"), dir.join("Zinnia.craft")).unwrap();
    // The open browser is still its original snapshot, as before. Reopen
    // constructs a new List from the actual current directory names.
    assert_eq!(old.names[old.selected], "Zephyr");
    let mut fresh = List::new(library.names().unwrap(), "");
    assert!(!fresh.names.iter().any(|n| n == "Zephyr"));
    fresh.type_prefix(b"Zi");
    assert_eq!(fresh.names[fresh.selected], "Zinnia");
    assert_eq!(
        fs::read(dir.join("Zinnia.craft")).unwrap(),
        b"original bytes"
    );
    fs::remove_dir_all(dir).unwrap();
}
