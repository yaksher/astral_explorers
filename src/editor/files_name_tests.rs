//! Pure filename policy tests; no file creation or game-state operations.
use super::*;

const DEVICE: &str = "Choose a name other than a reserved Windows device";
const CHARACTERS: &str = "Windows filenames cannot use < > \" | ? *";

#[test]
fn windows_reserved_basenames_are_case_insensitive_even_with_extensions() {
    let mut names = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"]
        .map(str::to_owned)
        .to_vec();
    for n in 0..=9 {
        names.push(format!("COM{n}"));
        names.push(format!("LPT{n}"));
    }
    for name in names {
        for spelling in [name.clone(), name.to_ascii_lowercase()] {
            for suffix in ["", ".", ".txt", ".tar.gz", " .txt"] {
                let title = format!("{spelling}{suffix}");
                assert_eq!(validate_for_platform(&title, true), Err(DEVICE), "{title}");
                assert_eq!(validate_for_platform(&title, false), Ok(()), "{title}");
            }
        }
    }
    for title in ["cOn", "CoM5", "lPt3", "cOnOuT$.v2", "com1 .x", "nul..x"] {
        assert_eq!(validate_for_platform(title, true), Err(DEVICE), "{title}");
    }
}

#[test]
fn windows_only_forbidden_characters_preserve_other_platforms() {
    for c in ['<', '>', '"', '|', '?', '*'] {
        let title = format!("Demo{c}Lab");
        assert_eq!(validate_for_platform(&title, true), Err(CHARACTERS));
        assert_eq!(validate_for_platform(&title, false), Ok(()));
        assert_eq!(
            validate(&title),
            validate_for_platform(&title, cfg!(windows))
        );
    }
}

#[test]
fn allowable_near_misses_and_suffix_rules() {
    for title in [
        "Demo",
        "Demo.",
        "Demo..",
        "Demo .v2",
        "CONSOLE",
        "AUXiliary",
        "COM10",
        "LPT10",
        "COM01",
        "COM",
        "LPT",
        "CONIN",
        "CONOUT",
        "demo.CON",
        "demo.COM1",
        "My NUL",
        "xCON",
        "CON-v2",
        "COM1x",
        "Demo's v2",
        "Demo [A] #3",
        "Pilot + 1",
    ] {
        for windows in [false, true] {
            assert_eq!(validate_for_platform(title, windows), Ok(()), "{title}");
        }
    }
    // The title may end in a period because the actual path appends
    // .craft. Spaces at either end are already rejected on all platforms.
    for title in ["Demo ", " Demo", "Demo. ", " Demo."] {
        for windows in [false, true] {
            assert_eq!(
                validate_for_platform(title, windows),
                Err("Remove leading dots or surrounding spaces"),
                "{title}"
            );
        }
    }
}

#[test]
fn existing_error_precedence_and_native_dispatch_are_unchanged() {
    for (title, expected) in [
        ("", "Enter a craft name"),
        ("   ", "Enter a craft name"),
        ("COM¹", "Use letters A-Z, numbers, spaces or punctuation"),
        (".CON", "Remove leading dots or surrounding spaces"),
        ("NUL ", "Remove leading dots or surrounding spaces"),
        ("NUL:x", "No slashes, colons or control characters"),
        ("A/?", "No slashes, colons or control characters"),
        ("A\\*", "No slashes, colons or control characters"),
        ("A\n", "Remove leading dots or surrounding spaces"),
        ("A\0B", "No slashes, colons or control characters"),
    ] {
        for windows in [false, true] {
            assert_eq!(
                validate_for_platform(title, windows),
                Err(expected),
                "{title:?}"
            );
        }
        assert_eq!(validate(title), Err(expected));
    }
    for windows in [false, true] {
        assert_eq!(validate_for_platform(&"A".repeat(48), windows), Ok(()));
        assert_eq!(
            validate_for_platform(&"A".repeat(49), windows),
            Err("Use 48 characters or fewer")
        );
    }
}
