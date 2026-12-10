//! File: log/tests.rs
//! Purpose: Protect the rule that the log lines the harnesses wait for are ones the app writes.
//! Contents: `sources`, `code`, `slots`, `written_lines` and `begins`, the check that every log line a harness parses is written by a log call in the app, and the check of that matching.

use super::stage_line;

/// Appends the text of every Rust file under a folder, test files left out and each blanked by `code`, each file after a `// file: <folder>/<name>` line. Inputs: the folder, the text to append to.
fn sources(dir: &std::path::Path, text: &mut String) {
    for entry in std::fs::read_dir(dir).unwrap().map(Result::unwrap) {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, text);
        } else if path.extension().is_some_and(|e| e == "rs") && path.file_name().is_some_and(|n| n != "tests.rs") {
            let parent = path.parent().and_then(|p| p.file_name()).unwrap().to_string_lossy();
            text.push_str(&format!("// file: {parent}/{}\n", path.file_name().unwrap().to_string_lossy()));
            text.push_str(&code(&std::fs::read_to_string(&path).unwrap()));
            text.push('\n');
        }
    }
}

/// The code of a Rust file: line and (nested) block comments and whole raw strings blanked to spaces, line ends kept; plain strings and char literals are stepped over whole, so a `//` or `"` inside them starts nothing. A log call kept in a comment or a raw string is then not code. Input: the file text. Return: the code.
fn code(text: &str) -> String {
    let (b, mut out, mut i) = (text.as_bytes(), text.as_bytes().to_vec(), 0);
    let ident = |at: usize| b[at].is_ascii_alphanumeric() || b[at] == b'_';
    while i < b.len() {
        let start = i;
        let hashes = b[i + 1..].iter().take_while(|&&c| c == b'#').count();
        let raw = b[i] == b'r'
            && b.get(i + 1 + hashes) == Some(&b'"')
            && (i == 0 || !ident(i - 1) || (b[i - 1] == b'b' && (i < 2 || !ident(i - 2))));
        if b[i..].starts_with(b"//") {
            i += b[i..].iter().position(|&c| c == b'\n').unwrap_or(b.len() - i);
        } else if b[i..].starts_with(b"/*") {
            let mut depth = 0;
            while i < b.len() {
                depth += i32::from(b[i..].starts_with(b"/*")) - i32::from(b[i..].starts_with(b"*/"));
                i += if b[i..].starts_with(b"/*") || b[i..].starts_with(b"*/") { 2 } else { 1 };
                if depth == 0 {
                    break;
                }
            }
        } else if raw {
            let close = [&b"\""[..], &b"#".repeat(hashes)].concat();
            i += 2 + hashes + b[i + 2 + hashes..].windows(close.len()).position(|w| w == close).unwrap_or(b.len()) + close.len();
        } else {
            if b[i] == b'"' {
                i += 1;
                while i < b.len() && b[i] != b'"' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
            } else if b[i] == b'\'' {
                let len = text[i + 1..].chars().next().map_or(0, char::len_utf8);
                i += if b.get(i + 1) == Some(&b'\\') {
                    b.get(i + 3..).and_then(|r| r.iter().position(|&c| c == b'\'')).map_or(0, |p| p + 3)
                } else if b.get(i + 1 + len) == Some(&b'\'') {
                    len + 1
                } else {
                    0
                };
            }
            i += 1;
            continue;
        }
        i = i.min(b.len());
        out[start..i].iter_mut().filter(|c| **c != b'\n').for_each(|c| *c = b' ');
    }
    String::from_utf8(out).unwrap()
}

/// The text of `{}`, `{name}` and `{name:?}` slots all made `{}`, so a template and the format literal it came from compare equal. Input: the text. Return: the normalized text.
fn slots(text: &str) -> String {
    regex::Regex::new(r"\{[^{}]*\}").unwrap().replace_all(text, "{}").into_owned()
}

/// The start of every line the source writes to the log: the first string argument of a `note(` call (plain or `&format!(`), and `selection: ` plus that of a `notice(` call in `src/selection.rs`, whose `notice` logs it. Input: the source from `sources`. Return: the lines, slots normalized.
fn written_lines(source: &str) -> Vec<String> {
    let call = regex::Regex::new(r#"\b(note|notice)\(\s*(?:&format!\(\s*)?"((?:[^"\\]|\\.)*)""#).unwrap();
    let mut lines = Vec::new();
    for file in source.split("// file: ").skip(1) {
        let in_selection = file.starts_with("src/selection.rs\n");
        for found in call.captures_iter(file) {
            match &found[1] {
                "note" => lines.push(slots(&found[2])),
                _ if in_selection => lines.push(slots(&format!("selection: {}", &found[2]))),
                _ => {}
            }
        }
    }
    lines
}

/// Whether a written line is the line a template names: it starts with the template and ends there or goes on with punctuation, unless the template ends in a space (a prefix by design), so `selection: press` is not satisfied by `selection: press ignored: {}`. Inputs: the written line and the template, slots normalized. Return: whether it matches.
fn begins(line: &str, template: &str) -> bool {
    line.strip_prefix(template)
        .is_some_and(|rest| rest.is_empty() || template.ends_with(' ') || rest.starts_with(|c: char| c.is_ascii_punctuation()))
}

/// Every log line a harness parses (`scripts/lib/log-lines.json`, `{}` for a number, `{name}` for a word; the harness matches it as a prefix) is one the app writes (cue-gpui's own lines, named `gpui_...`, are looked for in `crates/`, every other in `src/`): a `stage: <name> at {} ms` line names a stage the source passes to `log::stage` and matches `stage_line`, any other is a line a log call in the source writes (`written_lines`, matched by `begins`), so a template kept only in a comment, a doc line or another string does not count. A renamed line fails here instead of timing out in a Windows run.
#[test]
fn harness_log_lines_are_written_by_the_app() {
    let lines: serde_json::Value = serde_json::from_str(include_str!("../../../scripts/lib/log-lines.json")).unwrap();
    let [tauri, gpui] = ["src", "../crates"].map(|folder| {
        let mut source = String::new();
        sources(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(folder), &mut source);
        (written_lines(&source), source)
    });
    for (name, template) in lines.as_object().unwrap() {
        let (written, source) = if name.starts_with("gpui_") { &gpui } else { &tauri };
        let template = template.as_str().unwrap();
        let found = match template.strip_prefix("stage: ").and_then(|t| t.strip_suffix(" at {} ms")) {
            Some(stage) => {
                source.contains(&format!("stage(\"{stage}\")")) && stage_line(stage, 7, "t").starts_with(&template.replace("{}", "7"))
            }
            None => written.iter().any(|line| begins(line, &slots(template))),
        };
        assert!(found, "{name}: no Rust log call writes {template:?}");
    }
}

/// A template counts only when a log call in code writes it: one kept in a line or block comment, a raw string or a plain string does not, a `"` char literal or a `//` inside a string does not hide later code, a `format!` slot of any name matches, a `notice` counts in `src/selection.rs` only, and a template that is only the start of a longer word run of another line does not.
#[test]
fn only_log_calls_write_lines() {
    let file = |name: &str, body: &str| format!("// file: {name}\n{}\n", code(body));
    let a = "let x = \"cue: comment only\"; // note(\"cue: line\")\nnote(&format!(\n    \"cue: {state:?} in {} ms\", s, t));\n/* note(\"cue: block /* nested */ still\") */\nlet r = r#\"note(\"cue: raw\")\"#;\nlet c = '\"'; let u = \"http://x\"; note(\"cue: after\");\nnotice(\"elsewhere\");";
    let source = [
        file("src/a.rs", a),
        file("win/selection.rs", "notice(\"other selection\");"),
        file("src/selection.rs", "notice(\"Nothing here\");"),
    ]
    .concat();
    let lines = written_lines(&source);
    assert_eq!(lines, ["cue: {} in {} ms", "cue: after", "selection: Nothing here"]);
    assert!(!lines.iter().any(|l| begins(l, &slots("cue: comment only"))));
    assert!(lines.iter().any(|l| begins(l, &slots("cue: {outcome} in {} ms"))));
    assert!(
        begins("selection: Nothing here", "selection: Nothing here") && begins("selection: Nothing here, too", "selection: Nothing here")
    );
    assert!(
        !begins("selection: press ignored: {}", "selection: press") && begins("selection: press ignored: {}", "selection: press ignored: ")
    );
}
