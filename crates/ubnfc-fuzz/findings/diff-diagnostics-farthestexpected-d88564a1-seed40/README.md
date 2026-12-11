# diff-diagnostics-farthestexpected-d88564a1-seed40

seed: 40 / 入力 0 code point / 縮小 0 回

## signature

`diff:/diagnostics/*/farthestExpected/*`

## 入力（JSON escape）

```json
""
```

## 文法

```ubnf
grammar Fuzz {
  @whitespace: javaStyle
  @package: fuzz.generated
  token T0 = org.unlaxer.parser.elementary.SingleQuotedParser
  token T1 = NumberParser
  @skip L0 ::= '*';
  @mapping(Node.A, params=[w]) VA ::= 'p' @w T1;
  @mapping(Node.B, params=[w]) VB ::= 'q' @w T0{0,2};
  @mapping(Node) Node ::= VA | VB;
  M0 ::= '+' ')' @v1 Node | ')'+ ';' @v2 '(';
  @mapping(C1, params=[v3, v4, v5]) @recovery(sync=';') @predictiveChoice @scopeTree(mode=dynamic) @backref(name=v5) M1 ::= 'あ' @v3 { '\n' } | { T1 @v4 '('* @v5 'ab' } L0*;
  @recovery(AUTO) M2 ::= 'c' { '😀'+ '😀'* @v6 };
  @root @mapping(Top, params=[head, tail]) Root ::= M1 @head '😀' @head ( ',' @tail [ '😀' T1* ] )* @tail;
}
```

## 観測差（左 Java / 右 Rust）

- `/diagnostics/0/farthestExpected/7`: java=`"'😀'"` rust=`"'あ'"`
- `/diagnostics/0/farthestExpected/8`: java=`"Chain"` rust=`"'😀'"`
- `/diagnostics/0/farthestExpected/9`: java=`<欠落>` rust=`"Chain"`

## 応答

```json
java = {"accepted":false,"allConsumed":false,"ast":null,"captures":[],"catalogOccurrences":[],"catalogs":[],"consumed":0,"declarations":[],"diagnostics":[{"expected":["' '","'*'","'*/'","'.'","'/*'","'//'","'ab'","'😀'","Chain","DigitParser","NumberParser","OneOrMore","SignParser","__CaptureSite"],"farthestExpected":["' '","'*'","'*/'","'.'","'/*'","'//'","'ab'","'😀'","Chain","DigitParser","NumberParser","OneOrMore","SignParser","__CaptureSite"],"farthestOffset":0,"kind":"syntax","offset":0,"origin":"Mapper.diagnose"}],"fullConsumed":0,"fullMatched":0,"id":0,"lexical":[],"mappingError":null,"matched":0,"nativeFailure":{"consumed":0,"expected":["' '","'*'","'*/'","'.'","'/*'","'//'","'ab'","'😀'","Chain","DigitParser","NumberParser","OneOrMore","SignParser","__CaptureSite"],"matched":0,"offset":0},"occurrences":[],"parsedStatus":"failed","prefixCaptures":[],"recoveries":[],"references":[],"scope":{"declarations":[],"depth":0,"diagnostics":[],"events":[],"mode":["dynamic"],"references":[],"resolutions":[]},"scopeDepth":0,"value":null}
rust = {"accepted":false,"allConsumed":false,"ast":null,"captures":[],"catalogOccurrences":[],"catalogs":[],"consumed":0,"declarations":[],"diagnostics":[{"deepestRule":"Fuzz::L0","expected":["あ","T1","*","😀"],"farthestExpected":["' '","'*'","'*/'","'.'","'/*'","'//'","'ab'","'あ'","'😀'","Chain","DigitParser","NumberParser","OneOrMore","SignParser","__CaptureSite"],"farthestOffset":0,"kind":"syntax","offset":0,"origin":"Mapper.diagnose","rulePath":["Fuzz::Root","Fuzz::M1","Fuzz::L0"]}],"fullConsumed":0,"fullMatched":0,"hints":[{"deepestRule":"Fuzz::L0","expected":["あ","T1","*","😀"],"offset":0,"rulePath":["Fuzz::Root","Fuzz::M1","Fuzz::L0"]}],"id":0,"lexical":[],"mappingError":null,"matched":0,"occurrences":[],"parsedStatus":"failed","prefixCaptures":[],"recoveries":[],"references":[],"scope":{"declarations":[],"depth":0,"diagnostics":[],"events":[],"mode":["dynamic"],"references":[],"resolutions":[]},"scopeDepth":0,"value":null}
```
