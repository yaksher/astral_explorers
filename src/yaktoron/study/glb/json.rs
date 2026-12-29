//! GLB 2.0 requires a UTF-8 JSON chunk. Walk the scene once at the file
//! boundary, rejecting TOML values that can't represent glTF metadata.
use std::io::{self, Write};
use toml::{Table, Value};

pub(super) fn encode(scene: Table) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    write_value(&mut out, &Value::Table(scene))?;
    out.resize(out.len().next_multiple_of(4), b' ');
    Ok(out)
}

fn string(out: &mut Vec<u8>, text: &str) -> io::Result<()> {
    out.push(b'"');
    for byte in text.bytes() {
        match byte {
            b'"' | b'\\' => out.extend_from_slice(&[b'\\', byte]),
            0..=31 => write!(out, "\\u{byte:04x}")?,
            _ => out.push(byte),
        }
    }
    out.push(b'"');
    Ok(())
}

fn write_value(out: &mut Vec<u8>, value: &Value) -> io::Result<()> {
    match value {
        Value::String(s) => string(out, s)?,
        Value::Boolean(b) => write!(out, "{b}")?,
        Value::Integer(n) => write!(out, "{n}")?,
        // Keep a decimal point on whole floats and compact exponents for small values.
        Value::Float(f) if f.is_finite() => write!(out, "{f:?}")?,
        Value::Float(_) | Value::Datetime(_) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "GLB metadata cannot contain a non-finite number or a date",
            ));
        }
        Value::Array(items) => {
            out.push(b'[');
            for (i, item) in items.iter().enumerate() {
                if i != 0 {
                    out.push(b',');
                }
                write_value(out, item)?;
            }
            out.push(b']');
        }
        Value::Table(fields) => {
            out.push(b'{');
            for (i, (key, value)) in fields.iter().enumerate() {
                if i != 0 {
                    out.push(b',');
                }
                string(out, key)?;
                out.push(b':');
                write_value(out, value)?;
            }
            out.push(b'}');
        }
    }
    Ok(())
}

#[test]
fn keys_and_values_preserve_unicode_and_escape_json_controls() {
    let mut scene = Table::new();
    scene.insert("星\t\"\\".into(), "🚀\0\u{8}\n\u{c}\r\u{1f}\"\\".into());
    let chunk = encode(scene).unwrap();
    assert_eq!(chunk.len() % 4, 0);
    assert_eq!(
        std::str::from_utf8(&chunk).unwrap().trim_end_matches(' '),
        r#"{"星\u0009\"\\":"🚀\u0000\u0008\u000a\u000c\u000d\u001f\"\\"}"#
    );
}

#[test]
fn nested_values_keep_numbers_and_booleans_unquoted() {
    let scene = toml::toml! { data = [{}, [], true, false, -1, 0.25, -0.0] };
    let chunk = encode(scene).unwrap();
    assert_eq!(
        std::str::from_utf8(&chunk).unwrap().trim_end_matches(' '),
        r#"{"data":[{},[],true,false,-1,0.25,-0.0]}"#
    );
}

#[test]
fn finite_extremes_round_trip() {
    for n in [f64::MIN, -0.0, f64::from_bits(1), f64::MAX] {
        let mut bytes = Vec::new();
        write_value(&mut bytes, &Value::Float(n)).unwrap();
        let number = std::str::from_utf8(&bytes).unwrap();
        assert_eq!(number.parse::<f64>().unwrap().to_bits(), n.to_bits());
    }
}

#[test]
fn unsupported_values_fail_even_inside_arrays() {
    for value in [
        Value::Float(f64::NAN),
        Value::Float(f64::INFINITY),
        Value::Float(f64::NEG_INFINITY),
        Value::Datetime("2026-12-29".parse().unwrap()),
    ] {
        let mut scene = Table::new();
        scene.insert("data".into(), Value::Array(vec![value]));
        assert_eq!(
            encode(scene).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}
