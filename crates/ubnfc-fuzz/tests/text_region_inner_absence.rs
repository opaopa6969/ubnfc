//! text だけの領域の capture は、内側の 0 回の反復・省略があっても、空でない範囲に一致したら
//! **一致範囲の字句 1 つ**を値にすることを両バックエンドで確かめる（D-159、D-032）。
//!
//! 直接 capture の帯の seed 1000017 で、根の `Op0 @head [ ')'{0,} '('+ % ',' ]{1,} @head` が
//! 入力 `x1*zz * ab*zz(0:  2 x1'😀'` に対して java=`head: [Bin0]`、rust=`head: [Bin0, "("]` を返した
//! （`diff:/ast/fields/head/*`）。`head` は node と字句が混ざる field で、値の列を読む。Java の
//! `combine` は 0 回の反復が残す「値なし」（空の values）を連接全体へ伝え、字句の `'('`（plain text）は
//! 値の列に数えないので、領域の字句が消えていた。text だけの field は字句を読むので差が出ない。
//! Rust は text だけの領域に値の event を作らず、字句を値にする。D-032 の「site より内側の量指定子は
//! 意味値だけを増やす（text だけの領域は一致範囲全体で 1 つの値）」に揃え、Java を直した。
//! 量指定の無い site の空の一致は字句 1 つ（`""`）を値にする（D-163、#244。固定した Classic で観測）。
//! 量指定の site は出現ごとの値で、0 回なら値なし。
//!
//! 1 要素の群の中の省略・反復を直接 capture する形（`[ ')'* '(' ]{1,} @head`・`( ')'* ) @head`・
//! `( ')'* )+ @head`）は、#253 から Classic と同じく front が E-NESTED-CONTAINER-CAPTURE で拒否する
//! （D-169）。同じ領域は、拒否の hint のとおり内側の要素を capture する形（`[ ( ')'* '(' ) @head ]{1,}`）と、
//! 規則 `C` に名前を付けた形（`C+ @head`）で確かめる。
//!
//! 前提ツールは `campaign.rs` と同じ（`javac` / `java` / mvn 済みの ubnfc-java / `ubnfc-rust`）。

use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Command;
use ubnfc_fuzz::engine::Engine;
use ubnfc_fuzz::model::{Atom, Body, Element, Grammar, Quant, Rule, Seq};
use ubnfc_fuzz::observe::differences;
use ubnfc_harness::runner::Backend;

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn scratch() -> Scratch {
    let output = Command::new("mktemp").arg("-d").output().unwrap();
    assert!(output.status.success());
    Scratch(PathBuf::from(
        String::from_utf8(output.stdout).unwrap().trim(),
    ))
}

fn lit(text: &str) -> Element {
    Element::new(Atom::Literal(text.into()))
}
fn reference(name: &str) -> Element {
    Element::new(Atom::Ref(name.into()))
}
fn quantified(mut element: Element, quant: Quant) -> Element {
    element.quant = Some(quant);
    element
}
fn captured(mut element: Element, name: &str) -> Element {
    element.capture = Some(name.into());
    element
}
fn group(items: Seq) -> Element {
    Element::new(Atom::Group(Body::single(items)))
}
/// `')'*`
fn closers() -> Element {
    quantified(lit(")"), Quant::Star)
}

/// `@enum E ::= 'alpha'`、写像 `M ::= 'm' E @v`、text だけの `R ::= ')'* '('`・`C ::= ')'*`、
/// 根 `Root ::= M @head <region> @head`（`head` は node と字句が混ざる field）。
fn grammar(name: &str, region: Element) -> Grammar {
    grammar_with_root(
        name,
        vec![captured(reference("M"), "head"), captured(region, "head")],
    )
}

/// `grammar` と同じ規則で、根の本体だけを与える。
fn grammar_with_root(name: &str, root: Seq) -> Grammar {
    Grammar {
        name: name.to_owned(),
        settings: vec!["@package: fuzz.generated".to_owned()],
        templates: Vec::new(),
        tokens: Vec::new(),
        rules: vec![
            Rule::plain(
                vec!["@enum".to_owned()],
                "E".into(),
                Body::single(vec![lit("alpha")]),
            ),
            Rule::plain(
                vec!["@mapping(A, params=[v])".to_owned()],
                "M".into(),
                Body::single(vec![lit("m"), captured(reference("E"), "v")]),
            ),
            Rule::plain(
                Vec::new(),
                "R".into(),
                Body::single(vec![closers(), lit("(")]),
            ),
            Rule::plain(Vec::new(), "C".into(), Body::single(vec![closers()])),
            Rule::plain(
                vec![
                    "@root".to_owned(),
                    "@mapping(Top, params=[head])".to_owned(),
                ],
                "Root".into(),
                Body::single(root),
            ),
        ],
        import: None,
        features: Default::default(),
    }
}

/// 両 backend の応答を突き合わせ、全入力受理した応答の `head` を返す（Java 側）。
fn agree(engine: &mut Engine, grammar: &Grammar, inputs: &[&str]) -> Vec<Value> {
    let built = engine
        .prepare(grammar)
        .unwrap_or_else(|d| panic!("{}: {} {}", grammar.name, d.code, d.message));
    let inputs: Vec<String> = inputs.iter().map(|s| (*s).to_owned()).collect();
    let java = engine.run(&built, Backend::Java, &inputs);
    let rust = engine.run(&built, Backend::Rust, &inputs);
    let mut values = Vec::new();
    for (index, input) in inputs.iter().enumerate() {
        let found = differences(&java[index], &rust[index]);
        assert!(
            found.is_empty(),
            "{} {input:?}: {found:#?}\njava={}\nrust={}",
            grammar.name,
            java[index],
            rust[index]
        );
        assert_eq!(
            java[index]["allConsumed"],
            Value::Bool(true),
            "{} {input:?}: {}",
            grammar.name,
            java[index]
        );
        values.push(java[index]["ast"]["fields"]["head"].clone());
    }
    values
}

#[test]
fn text_regions_keep_their_lexeme_past_inner_absences_on_both_backends() {
    ubnfc_fuzz::tune_generated_builds();
    let scratch = scratch();
    let mut engine = Engine::new(scratch.0.clone());
    let a = json!({"type": "A", "span": [0, 6], "fields": {"v": "ALPHA"}});

    // seed 1000017 の形を縮めたもの: 0 回の `')'*` の後ろの `'('`。
    let cases: Vec<(&str, Element, &[&str], Vec<Value>)> = vec![
        (
            "TextRegionGroup",
            group(vec![closers(), lit("(")]),
            &["malpha(", "malpha)("],
            vec![json!([a, "("]), json!([a, ")("])],
        ),
        (
            // site の量指定子は出現の数、項目ごとに字句 1 つ。
            "TextRegionRepeatedGroup",
            quantified(group(vec![closers(), lit("(")]), Quant::Plus),
            &["malpha((", "malpha)(("],
            vec![json!([a, "(", "("]), json!([a, ")(", "("])],
        ),
        (
            "TextRegionRule",
            reference("R"),
            &["malpha(", "malpha)("],
            vec![json!([a, "("]), json!([a, ")("])],
        ),
        (
            "TextRegionInnerOptional",
            quantified(
                group(vec![quantified(lit(")"), Quant::Question), lit("(")]),
                Quant::Question,
            ),
            &["malpha", "malpha(", "malpha)("],
            vec![json!([a]), json!([a, "("]), json!([a, ")("])],
        ),
        (
            "TextRegionNested",
            group(vec![lit("("), group(vec![closers()])]),
            &["malpha(", "malpha()"],
            vec![json!([a, "("]), json!([a, "()"])],
        ),
        (
            // #244: 字句だけの規則への参照の空の一致。旧 Java は値なし、Rust は `""`。
            "TextRegionEmptyRule",
            reference("C"),
            &["malpha", "malpha))"],
            vec![json!([a, ""]), json!([a, "))"])],
        ),
        (
            // 量指定の site は出現ごと: 0 回なら値なし、空の一致の周回も 1 出現（Classic と同じ）。
            // `( ')'* )+` は D-169 で拒否するので、規則 `C` に名前を付けて繰り返す。
            "TextRegionEmptyRepeated",
            quantified(reference("C"), Quant::Plus),
            &["malpha", "malpha)"],
            vec![json!([a, ""]), json!([a, ")", ""])],
        ),
        (
            "TextRegionAbsentRepeat",
            closers(),
            &["malpha", "malpha)"],
            vec![json!([a]), json!([a, ")"])],
        ),
    ];
    for (name, region, inputs, expected) in cases {
        let grammar = grammar(name, region);
        assert_eq!(agree(&mut engine, &grammar, inputs), expected, "{name}");
    }

    // `[ ')'* '(' ]{1,} @head` は D-169 で拒否するので、内側の要素を capture する
    // （`M @head [ ( ')'* '(' ) @head ]{1,}`）。省略が一致しない周回は値にならない。
    let inner = grammar_with_root(
        "TextRegionOptionalRepeated",
        vec![
            captured(reference("M"), "head"),
            quantified(
                Element::new(Atom::Optional(Body::single(vec![captured(
                    group(vec![closers(), lit("(")]),
                    "head",
                )]))),
                Quant::Bounded(1, None),
            ),
        ],
    );
    assert_eq!(
        agree(&mut engine, &inner, &["malpha(", "malpha()("]),
        vec![json!([a, "("]), json!([a, "(", ")("])],
        "TextRegionOptionalRepeated"
    );

    // D-169（#253）: 1 要素の群の中の省略・反復への flat な capture は、Classic と同じく拒否する。
    for (name, region) in [
        (
            "TextRegionOptionalRepeatedInline",
            quantified(
                Element::new(Atom::Optional(Body::single(vec![closers(), lit("(")]))),
                Quant::Bounded(1, None),
            ),
        ),
        // D-163 の `( ')'* ) @head`（固定した Classic d3ea73e8 は受理し、`""` を値にしていた）。
        ("TextRegionEmptyInline", group(vec![closers()])),
        (
            "TextRegionEmptyRepeatedInline",
            quantified(group(vec![closers()]), Quant::Plus),
        ),
    ] {
        let grammar = grammar(name, region);
        let discard = engine
            .prepare(&grammar)
            .err()
            .unwrap_or_else(|| panic!("{name}: accepted"));
        assert_eq!(
            discard.code, "E-NESTED-CONTAINER-CAPTURE",
            "{name}: {}",
            discard.message
        );
    }
}
