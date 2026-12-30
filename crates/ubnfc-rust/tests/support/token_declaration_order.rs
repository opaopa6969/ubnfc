//! #301: 規則のあとに置いた token 宣言が、前に集めた文法と同じ生成物になることを両 backend で確かめる。
//!
//! 生成コードは式の ID に文法の中の位置（`expr:g.ubnf:116:119:…`）を持つので、宣言を動かすだけで
//! ID の数字が変わる。そこで、規則の前に空白を足して両方の規則の位置を揃えてから、bytes を比べる。

use super::adapters::backend_and_java;
use super::*;

/// 各規則の位置（code point）が揃うまで、前にある側の規則の直前に空白を足す。
fn align(mut left: String, mut right: String) -> [String; 2] {
    let starts = |source: &str| -> Vec<(usize, usize)> {
        let file = ubnfc_front::syntax::parse_file(source).unwrap();
        file.grammars
            .iter()
            .flat_map(|g| &g.rules)
            .map(|r| (r.span.start, source[..r.span.start].chars().count()))
            .collect()
    };
    let columns = |source: &str| starts(source).into_iter().map(|s| s.1).collect::<Vec<_>>();
    let count = starts(&left).len();
    assert_eq!(count, starts(&right).len());
    for index in 0..count {
        let (a, b) = (starts(&left)[index], starts(&right)[index]);
        let (shorter, at) = if a.1 < b.1 {
            (&mut left, a.0)
        } else {
            (&mut right, b.0)
        };
        shorter.insert_str(at, &" ".repeat(a.1.abs_diff(b.1)));
    }
    assert_eq!(columns(&left), columns(&right));
    [left, right]
}

fn files(root: &Path, folder: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(root, &path, out);
        } else {
            let name = path.strip_prefix(root).unwrap().to_owned();
            out.insert(name, fs::read(&path).unwrap());
        }
    }
}

fn emit(ir: &GrammarIr, folder: &Path, java: Option<&Path>) -> BTreeMap<PathBuf, Vec<u8>> {
    fs::create_dir_all(folder).unwrap();
    let out = folder.join("out");
    if let Some(classes) = java {
        let path = folder.join("grammar.ir.json");
        fs::write(&path, to_canonical_json(ir)).unwrap();
        successful(
            Command::new("java")
                .arg("-cp")
                .arg(classes)
                .args(["org.unlaxer.ubnfc.java.Main", "--ir"])
                .arg(path)
                .arg("--out")
                .arg(&out)
                .args(["--package", "target", "--emit-driver"]),
            "Java 生成",
        );
    } else {
        let options = ubnfc_rust::EmitOptions {
            emit_lsp: true,
            emit_dap: true,
            ..Default::default()
        };
        ubnfc_rust::emit(ir, &options)
            .unwrap()
            .write_to(&out)
            .unwrap();
    }
    let mut result = BTreeMap::new();
    files(&out, &out, &mut result);
    assert!(result.len() > 3);
    result
}

#[test]
fn late_tokens_generate_the_same_bytes_as_grouped_tokens() {
    let cases: Value = serde_json::from_str(include_str!(
        "../../../../fixtures/spec-corpus/token-declaration-order/cases.json"
    ))
    .unwrap();
    let (_, java) = backend_and_java();
    let scratch = Scratch::new().unwrap();
    for case in cases.as_array().unwrap() {
        let id = case["id"].as_str().unwrap();
        let sources = align(
            case["source"].as_str().unwrap().into(),
            case["grouped"].as_str().unwrap().into(),
        );
        let [late, grouped] = [0, 1].map(|index| {
            let ir = compile(&sources[index]).unwrap_or_else(|e| panic!("{id}: {e}"));
            emit(
                &ir,
                &scratch.0.join(format!("{id}-{index}")),
                java.as_deref(),
            )
        });
        assert_eq!(
            late.keys().collect::<Vec<_>>(),
            grouped.keys().collect::<Vec<_>>(),
            "{id}"
        );
        for (name, bytes) in &late {
            assert!(bytes == &grouped[name], "{id}: {}", name.display());
        }
    }

    // 生成した consumer が動くことを、交互に並べた文法で確かめる。
    let source = cases[1]["source"].as_str().unwrap();
    let folder = scratch.0.join("consumer");
    fs::create_dir(&folder).unwrap();
    let ir = compile(source).unwrap();
    let executable = generate(&to_canonical_json(&ir), &folder, java.as_deref()).unwrap();
    let requests = ["120", "a", ""]
        .iter()
        .enumerate()
        .map(|(id, input)| json!({"id": id, "grammar": "Order", "entry": null, "input": input, "options": {"lexical": true, "scope": false}}))
        .collect::<Vec<_>>();
    let responses = runner::exchange(&executable.program, &executable.args, &requests).unwrap();
    for (id, accepted) in [(0, true), (1, false), (2, false)] {
        assert_eq!(
            responses[&id]["allConsumed"],
            json!(accepted),
            "{}",
            responses[&id]
        );
    }
}
