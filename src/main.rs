use clap::Parser;
use std::collections::HashSet;
use std::fs;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "converttoxml",
    version,
    about = "Convert tab-separated records into XML"
)]
struct Args {
    #[arg(
        value_name = "INPUT",
        help = "Input file; read standard input when omitted"
    )]
    input: Option<PathBuf>,
}

fn escape_xml(value: &str) -> Result<String, String> {
    let mut escaped = String::new();
    for (index, character) in value.chars().enumerate() {
        if !matches!(character,
            '\u{9}' | '\u{A}' | '\u{D}'
            | '\u{20}'..='\u{D7FF}'
            | '\u{E000}'..='\u{FFFD}'
            | '\u{10000}'..='\u{10FFFF}'
        ) {
            return Err(format!(
                "forbidden XML 1.0 character U+{:04X} at character {}",
                u32::from(character),
                index + 1
            ));
        }
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            '\t' => escaped.push_str("&#9;"),
            '\n' => escaped.push_str("&#10;"),
            '\r' => escaped.push_str("&#13;"),
            other => escaped.push(other),
        }
    }
    Ok(escaped)
}

fn convert(input: &str) -> Result<String, String> {
    let input = input.strip_prefix('\u{FEFF}').unwrap_or(input);
    let mut lines = input.lines();
    let header = lines.next().ok_or("missing header line")?;
    let mut seen = HashSet::new();
    let mut columns = Vec::new();

    for (index, name) in header.split('\t').enumerate() {
        if name.is_empty() {
            return Err(format!("line 1, column {}: empty column name", index + 1));
        }
        if !seen.insert(name) {
            return Err(format!(
                "line 1, column {}: duplicate column name {name:?}",
                index + 1
            ));
        }
        columns.push(
            escape_xml(name).map_err(|error| format!("line 1, column {}: {error}", index + 1))?,
        );
    }

    let mut document = String::from("<Records>");
    for (index, line) in lines.enumerate() {
        let line_number = index + 2;
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != columns.len() {
            return Err(format!(
                "line {line_number}: expected {} fields, found {}",
                columns.len(),
                fields.len()
            ));
        }
        document.push_str("<Record>");
        for (column, (name, value)) in columns.iter().zip(fields).enumerate() {
            let escaped = escape_xml(value)
                .map_err(|error| format!("line {line_number}, column {}: {error}", column + 1))?;
            document.push_str("<Property Name=\"");
            document.push_str(name);
            document.push_str("\">");
            document.push_str(&escaped);
            document.push_str("</Property>");
        }
        document.push_str("</Record>");
    }
    document.push_str("</Records>\n");
    Ok(document)
}

fn run(args: Args) -> Result<(), String> {
    let input = match args.input {
        Some(path) => fs::read_to_string(&path)
            .map_err(|error| format!("could not read {}: {error}", path.display()))?,
        None => {
            let mut input = String::new();
            io::stdin()
                .lock()
                .read_to_string(&mut input)
                .map_err(|error| format!("could not read standard input: {error}"))?;
            input
        }
    };
    let document = convert(&input)?;
    let mut output = io::stdout().lock();
    output
        .write_all(document.as_bytes())
        .and_then(|()| output.flush())
        .map_err(|error| format!("could not write standard output: {error}"))
}

fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_records_and_escapes_values_and_names() {
        assert_eq!(
            convert("Na\"me\tCity\nAlice & Bob\t<York>\n").unwrap(),
            "<Records><Record><Property Name=\"Na&quot;me\">Alice &amp; Bob</Property><Property Name=\"City\">&lt;York&gt;</Property></Record></Records>\n"
        );
    }

    #[test]
    fn rejects_inconsistent_field_counts() {
        assert_eq!(
            convert("Name\tCity\nAlice\n").unwrap_err(),
            "line 2: expected 2 fields, found 1"
        );
        assert!(convert("Name\nAlice\tYork\n").is_err());
    }

    #[test]
    fn rejects_missing_empty_and_duplicate_headers() {
        assert!(convert("").is_err());
        assert!(convert("\n").is_err());
        assert!(convert("Name\t\n").is_err());
        assert!(convert("Name\tName\n").is_err());
    }

    #[test]
    fn rejects_forbidden_characters_in_headers_and_records() {
        for character in ['\0', '\u{B}', '\u{1F}', '\u{FFFE}', '\u{FFFF}'] {
            assert!(convert(&format!("Name{character}\n")).is_err());
            assert!(convert(&format!("Name\nAlice{character}\n")).is_err());
        }
    }

    #[test]
    fn handles_bom_crlf_unicode_and_empty_fields() {
        assert_eq!(
            convert("\u{FEFF}Name\tCity\r\nZoë\t\r\n").unwrap(),
            "<Records><Record><Property Name=\"Name\">Zoë</Property><Property Name=\"City\"></Property></Record></Records>\n"
        );
        assert_eq!(convert("Name\n").unwrap(), "<Records></Records>\n");
        assert_eq!(escape_xml("\t\n\r😀").unwrap(), "&#9;&#10;&#13;😀");
    }
}
