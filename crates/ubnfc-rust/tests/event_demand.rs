//! #308: 読む側のいない event を省いても、全 event を記録する解析（`occurrences: true`）と結果が同じであること。
//! 省く対象は生成時に IR から決めるので、値の読み方の違う規則（字句・引用符つき token・`@skip`・
//! 左因数分解・反復の capture・scope 効果）を 1 つの文法に集め、JSON の文法と合わせて比べる。
use std::{fs, path::Path, process::Command};
use ubnfc_front::ir::GrammarIr;
use ubnfc_rust::{emit, EmitOptions};

const PROBE: &str = r#"grammar DemandProbe {
  @ubnf: 2
  @package: org.example.demand
  @whitespace: javaStyle
  token NAME = IDENTIFIER
  token NUM = NUMBER
  token STR = SINGLE_QUOTED

  @root @mapping(Doc, params=[items, tail])
  Root ::= Sep { Item @items Sep } [ 'end' Quoted @tail ] ;
  Sep ::= { ';' | Mark } ;
  Mark ::= '#' NAME ;
  Item ::= Pair | Call | List | Wrapped | Plain ;

  @mapping(Pair, params=[key, value])
  Pair ::= 'let' NAME @key '=' Value @value | 'let' NAME @key ':' Quoted @value ;
  Value ::= Signed | Plain | '(' Value ')' ;
  @mapping(SignedNode, params=[text])
  Signed ::= ( [ '-' ] NUM ) @text ;
  @mapping(Plain, params=[text])
  Plain ::= STR @text ;
  Quoted ::= STR ;
  @mapping(Call, params=[name, args])
  Call ::= 'call' NAME @name '(' [ Value @args { ',' Value @args } ] ')' ;
  @mapping(ListNode, params=[names])
  List ::= '[' { Word @names } ']' ;
  Word ::= NAME | STR ;
  @mapping(Wrapped, params=[text])
  Wrapped ::= '<' ( Hidden STR ) @text '>' | '<' Plain @text '>' ;
  @skip Hidden ::= '!' NAME @ignored ;
}"#;

fn compile(path: &Path, text: &str) -> GrammarIr {
    ubnfc_front::pipeline::compile(path, &|_| Ok(text.to_owned()))
        .unwrap_or_else(|e| panic!("{}: {e:?}", path.display()))
        .ir
}

fn parser(ir: &GrammarIr) -> ubnfc_rust::GeneratedCrate {
    emit(ir, &EmitOptions { emit_driver: false, ..Default::default() }).unwrap()
}

#[test]
fn unread_events_are_dropped_without_changing_any_result() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let json = fs::read_to_string(root.join("examples/json/json.ubnf")).unwrap();
    let tmp = Command::new("mktemp").args(["-d", "/tmp/ubnfc-event-demand.XXXXXX"]).output().unwrap();
    assert!(tmp.status.success());
    let dir = std::path::PathBuf::from(String::from_utf8(tmp.stdout).unwrap().trim());
    for (name, text) in [("probe", PROBE), ("json", &json)] {
        parser(&compile(Path::new("demand.ubnf"), text)).write_to(dir.join("src").join(name)).unwrap();
    }
    fs::write(dir.join("Cargo.toml"), "[package]\nname=\"event-demand\"\nversion=\"0.0.0\"\nedition=\"2021\"\n[features]\njson=[]\n[workspace]\n").unwrap();
    fs::write(
        dir.join("src/lib.rs"),
        format!("#![allow(dead_code)]\npub mod probe;\npub mod json;\n{}", include_str!("support/event_demand_assertions.rs")),
    )
    .unwrap();
    let result = Command::new(env!("CARGO")).args(["test", "--offline"]).current_dir(&dir).output().unwrap();
    assert!(
        result.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn grammars_whose_readers_walk_every_event_keep_all_of_them() {
    // 回復は部分木の全 event を読む。この文法の生成物には、省く経路を出さない。
    let text = PROBE.replace("  Mark ::=", "  @recovery(sync=';')\n  Mark ::=");
    let with = parser(&compile(Path::new("demand.ubnf"), &text));
    assert!(!with.files["parser.rs"].contains("self.mute()"));
    assert!(!with.files["parser.rs"].contains("self.slim"));
    let without = parser(&compile(Path::new("demand.ubnf"), PROBE));
    assert!(without.files["parser.rs"].contains("self.mute()"));
}
