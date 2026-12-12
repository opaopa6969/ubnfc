# diff-ast-189b6e83-seed10

seed: 10 / 入力 1 code point / 縮小 0 回

## signature

`diff:/ast`

## 入力（JSON escape）

```json
"0"
```

## 文法

```ubnf
grammar Fuzz {
  @whitespace: javaStyle
  token T0 = NumberParser
  token T1 = CHAR_RANGE('a','f')
  L0 ::= '😀'* { 'x' 'c' @v1 } @v2 T0{1,} @v3 | [ '-'? @v4 ':' T0 @v5 ]+ T1;
  @skip L1 ::= { 'あ' @v6 } ( '\n'{2,} '-'{1} ')' @v7 | T0{2} @v8 T0{2,4} T0{0,} @v9 );
  @skip L2 ::= [ T1 @v10 ','* '-' ]+ @v11;
  M0 ::= T1 @v12 | '+' | { '-' L1 @v13 } L1* @v14;
  @root Root ::= T0 @head ( L2{0,} | '+' @v15 T1{2} % 'あ' @v16 ) @head;
}
```

## 観測差（左 Java / 右 Rust）

- `/ast`: java=`null` rust=`"0"`

## 応答

```json
java = {"accepted":true,"allConsumed":true,"ast":null,"captures":[{"name":"head","span":[0,1],"text":"0"},{"name":"head","span":[1,1],"text":""}],"catalogOccurrences":[],"catalogs":[],"consumed":1,"declarations":[],"diagnostics":[],"fullConsumed":1,"fullMatched":1,"id":0,"lexical":[{"completionOrder":0,"exprId":"expr:grammar.ubnf:373:375:body/0/tokenRef","occurrenceId":1,"parentOccurrenceId":0,"ruleId":"Fuzz::Root","span":[0,1],"token":"0"},{"completionOrder":1,"exprId":"expr:grammar.ubnf:277:297:body/0/0/optional","occurrenceId":8,"parentOccurrenceId":7,"ruleId":"Fuzz::L2","span":[1,1],"token":null},{"completionOrder":2,"exprId":"expr:grammar.ubnf:277:297:body/0/repeat/lower/helper/0","occurrenceId":7,"parentOccurrenceId":6,"ruleId":"Fuzz::L2","span":[1,1],"token":null},{"completionOrder":3,"exprId":"expr:grammar.ubnf:277:298:body/seq","occurrenceId":6,"parentOccurrenceId":5,"ruleId":"Fuzz::L2","span":[1,1],"token":null},{"completionOrder":4,"exprId":"expr:grammar.ubnf:384:386:body/1/0/0/0/ruleRef","occurrenceId":5,"parentOccurrenceId":4,"ruleId":"Fuzz::Root","span":[1,1],"token":null},{"completionOrder":5,"exprId":"expr:grammar.ubnf:384:390:body/1/0/0/repeat","occurrenceId":4,"parentOccurrenceId":3,"ruleId":"Fuzz::Root","span":[1,1],"token":null},{"completionOrder":6,"exprId":"expr:grammar.ubnf:384:407:body/1/0/choice","occurrenceId":3,"parentOccurrenceId":2,"ruleId":"Fuzz::Root","span":[1,1],"token":null},{"completionOrder":7,"exprId":"expr:grammar.ubnf:382:420:body/1/group","occurrenceId":2,"parentOccurrenceId":0,"ruleId":"Fuzz::Root","span":[1,1],"token":null},{"completionOrder":8,"exprId":"expr:grammar.ubnf:373:420:body/seq","occurrenceId":0,"parentOccurrenceId":-1,"ruleId":"Fuzz::Root","span":[0,1],"token":null}],"mappingError":null,"matched":1,"nativeFailure":{"consumed":1,"expected":["' '","'*/'","'-'","'.'","'/*'","'//'","DigitParser","EParser","ExponentParser","T1Parser","__CaptureSite"],"matched":1,"offset":1},"occurrences":[{"exprId":"expr:grammar.ubnf:373:375:body/0/tokenRef","kind":"token","occurrenceId":0,"parentOccurrenceId":2,"ruleId":"Fuzz::Root","span":[0,1]},{"exprId":"expr:grammar.ubnf:277:298:body/seq","kind":"rule","occurrenceId":1,"parentOccurrenceId":2,"ruleId":"Fuzz::L2","span":[1,1]},{"exprId":"expr:grammar.ubnf:373:420:body/seq","kind":"rule","occurrenceId":2,"parentOccurrenceId":null,"ruleId":"Fuzz::Root","span":[0,1]}],"parsedStatus":"succeeded","prefixCaptures":[{"binding":"Root:0","name":"head","span":[0,1],"text":"0"},{"binding":"Root:1","name":"head","span":[1,1],"text":""}],"recoveries":[],"references":[],"scope":{"declarations":[],"depth":0,"diagnostics":[],"events":[],"mode":[],"references":[],"resolutions":[]},"scopeDepth":0}
rust = {"accepted":true,"allConsumed":true,"ast":"0","captures":[{"name":"head","span":[0,1],"text":"0"},{"name":"head","span":[1,1],"text":""}],"catalogOccurrences":[],"catalogs":[],"consumed":1,"declarations":[],"diagnostics":[],"fullConsumed":1,"fullMatched":1,"hints":[{"deepestRule":"Fuzz::L2","expected":["T1"],"offset":1,"rulePath":["Fuzz::Root","Fuzz::L2"]}],"id":0,"lexical":[{"completionOrder":2,"exprId":"expr:grammar.ubnf:373:420:body/seq","occurrenceId":0,"parentOccurrenceId":null,"ruleId":"Fuzz::Root","span":[0,1]},{"completionOrder":1,"exprId":"expr:grammar.ubnf:277:298:body/seq","occurrenceId":1,"parentOccurrenceId":0,"ruleId":"Fuzz::L2","span":[1,1]},{"completionOrder":0,"exprId":"expr:grammar.ubnf:373:375:body/0/tokenRef","occurrenceId":2,"parentOccurrenceId":0,"ruleId":"Fuzz::Root","span":[0,1]}],"mappingError":null,"matched":1,"nodes":[],"occurrences":[{"exprId":"expr:grammar.ubnf:373:375:body/0/tokenRef","kind":"token","occurrenceId":0,"parentOccurrenceId":2,"ruleId":"Fuzz::Root","span":[0,1]},{"exprId":"expr:grammar.ubnf:277:298:body/seq","kind":"rule","occurrenceId":1,"parentOccurrenceId":2,"ruleId":"Fuzz::L2","span":[1,1]},{"exprId":"expr:grammar.ubnf:373:420:body/seq","kind":"rule","occurrenceId":2,"parentOccurrenceId":null,"ruleId":"Fuzz::Root","span":[0,1]}],"parsedStatus":"succeeded","prefixCaptures":[{"binding":"Root:0","name":"head","span":[0,1],"text":"0"},{"binding":"Root:1","name":"head","span":[1,1],"text":""}],"recoveries":[],"references":[],"scope":{"declarations":[],"depth":0,"diagnostics":[],"events":[],"mode":[],"references":[],"resolutions":[]},"scopeDepth":0,"texts":[[0,1,"0"]]}
```
