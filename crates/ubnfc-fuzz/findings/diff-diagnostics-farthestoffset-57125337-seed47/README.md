# diff-diagnostics-farthestoffset-57125337-seed47

seed: 47 / 入力 2 code point / 縮小 0 回

## signature

`diff:/diagnostics/*/farthestOffset`

## 入力（JSON escape）

```json
"ああ"
```

## 文法

```ubnf
grammar Fuzz {
  @whitespace: none
  @package: fuzz.generated
  token T0 = NEGATION('ab\n')
  L0 ::= ( T0 '+'{0,} % 'c' @v1 ){2,4} [ ';' @v2 '('? @v3 ]{2,3} 'x' | ';' T0 ( 'c' T0 @v4 'ab'{1} | 'ab' ){2,} @v5;
  @mapping(Node.A, params=[w]) VA ::= 'p' @w L0;
  @mapping(Node.B, params=[w]) VB ::= 'q' @w '+';
  @mapping(Node) Node ::= VA | VB;
  @mapping(C0, params=[v6, v7, v8]) @interleave(profile=commentsAndSpaces) @recovery(SKIP) @predictiveChoice @scopeTree(mode=dynamic) @declares(symbol=v6) @backref(name=v8) M0 ::= ',' @v6 '-' [ ';' ]+ | 'あ' | { ( ';'* '*' )+ { '😀' L0 @v7 T0 } 'ab' @v8 }{0,} % '=';
  @recovery(SKIP) M1 ::= ( 'ab' @v9 | 'a'? { 'x' } M0 @v10 ){1,2} % ',' '-'? % '(' ':'{2,3} @v11 | ';' @v12 [ Node @v13 '*' ]{0,} % '\n' @v14 { ( 'x'{0,} 'a'+ | '\n'* M0{2} @v15 ){2,3} };
  @interleave(profile=commentsAndSpaces) M2 ::= 'ab'+ '😀';
  @root @mapping(Top, params=[head]) Root ::= M0 @head;
}
```

## 観測差（左 Java / 右 Rust）

- `/diagnostics/0/farthestExpected/0`: java=`<欠落>` rust=`"' '"`
- `/diagnostics/0/farthestExpected/1`: java=`<欠落>` rust=`"'*/'"`
- `/diagnostics/0/farthestExpected/2`: java=`<欠落>` rust=`"','"`
- `/diagnostics/0/farthestExpected/3`: java=`<欠落>` rust=`"'-'"`
- `/diagnostics/0/farthestExpected/4`: java=`<欠落>` rust=`"'/*'"`
- `/diagnostics/0/farthestExpected/5`: java=`<欠落>` rust=`"'//'"`
- `/diagnostics/0/farthestOffset`: java=`1` rust=`0`

## 応答

```json
java = {"accepted":true,"allConsumed":false,"ast":null,"captures":[],"catalogOccurrences":[],"catalogs":[],"consumed":1,"declarations":[],"diagnostics":[{"expected":["end of input"],"farthestExpected":[],"farthestOffset":1,"kind":"trailing_input","offset":1,"origin":"Mapper.diagnose"}],"fullConsumed":1,"fullMatched":1,"id":0,"lexical":[],"mappingError":null,"matched":1,"nativeFailure":{"consumed":1,"expected":[],"matched":1,"offset":1},"occurrences":[],"parsedStatus":"succeeded","prefixCaptures":[{"binding":"Root:0","name":"head","span":[0,1],"text":"あ"}],"recoveries":[],"references":[],"scope":{"declarations":[],"depth":0,"diagnostics":[],"events":[{"action":"enter","length":0,"mode":"dynamic","name":"M0","offset":0,"order":0},{"action":"leave","length":0,"mode":"dynamic","name":"M0","offset":1,"order":1}],"mode":["dynamic"],"references":[],"resolutions":[]},"scopeDepth":0,"value":null}
rust = {"accepted":true,"allConsumed":false,"ast":null,"captures":[],"catalogOccurrences":[],"catalogs":[],"consumed":1,"declarations":[],"diagnostics":[{"deepestRule":"Fuzz::M0","expected":["end of input"],"farthestExpected":["' '","'*/'","','","'-'","'/*'","'//'"],"farthestOffset":0,"kind":"trailing_input","offset":1,"origin":"Mapper.diagnose","rulePath":["Fuzz::Root","Fuzz::M0"]}],"fullConsumed":1,"fullMatched":1,"hints":[{"deepestRule":"Fuzz::M0","expected":[","],"offset":0,"rulePath":["Fuzz::Root","Fuzz::M0"]}],"id":0,"lexical":[],"mappingError":null,"matched":1,"occurrences":[],"parsedStatus":"succeeded","prefixCaptures":[{"binding":"Root:0","name":"head","span":[0,1],"text":"あ"}],"recoveries":[],"references":[],"scope":{"declarations":[],"depth":0,"diagnostics":[],"events":[{"action":"enter","length":0,"mode":"dynamic","name":"M0","offset":0,"order":0},{"action":"leave","length":0,"mode":"dynamic","name":"M0","offset":1,"order":1}],"mode":["dynamic"],"references":[],"resolutions":[]},"scopeDepth":0,"value":null}
```
