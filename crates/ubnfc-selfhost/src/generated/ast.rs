//! 採用結果だけから構築する AST。数値 capture は字句 String。
#![allow(non_camel_case_types, non_snake_case)]
use super::api::Span;
#[derive(Clone,Debug,PartialEq)]
pub enum Ast { Text(String), Null,
g_UBNFAST_2e_UBNFFile(g_UBNFAST_2e_UBNFFile),
g_UBNFAST_2e_ImportDecl(g_UBNFAST_2e_ImportDecl),
g_UBNFAST_2e_GrammarDecl(g_UBNFAST_2e_GrammarDecl),
g_UBNFAST_2e_GlobalSetting(g_UBNFAST_2e_GlobalSetting),
g_UBNFAST_2e_StringSettingValue(g_UBNFAST_2e_StringSettingValue),
g_UBNFAST_2e_BlockSettingValue(g_UBNFAST_2e_BlockSettingValue),
g_UBNFAST_2e_KeyValuePair(g_UBNFAST_2e_KeyValuePair),
g_UBNFAST_2e_TokenDecl(g_UBNFAST_2e_TokenDecl),
g_UBNFAST_2e_DeclarativeTokenValue(g_UBNFAST_2e_DeclarativeTokenValue),
g_UBNFAST_2e_LexicalChoice(g_UBNFAST_2e_LexicalChoice),
g_UBNFAST_2e_LexicalSequence(g_UBNFAST_2e_LexicalSequence),
g_UBNFAST_2e_LexicalElement(g_UBNFAST_2e_LexicalElement),
g_UBNFAST_2e_LexicalLiteral(g_UBNFAST_2e_LexicalLiteral),
g_UBNFAST_2e_LexicalGroup(g_UBNFAST_2e_LexicalGroup),
g_UBNFAST_2e_LexicalOptional(g_UBNFAST_2e_LexicalOptional),
g_UBNFAST_2e_LexicalRepeat(g_UBNFAST_2e_LexicalRepeat),
g_UBNFAST_2e_LexicalLookahead(g_UBNFAST_2e_LexicalLookahead),
g_UBNFAST_2e_LexicalNegativeLookahead(g_UBNFAST_2e_LexicalNegativeLookahead),
g_UBNFAST_2e_LexicalCapture(g_UBNFAST_2e_LexicalCapture),
g_UBNFAST_2e_LexicalSameAs(g_UBNFAST_2e_LexicalSameAs),
g_UBNFAST_2e_LexicalRange(g_UBNFAST_2e_LexicalRange),
g_UBNFAST_2e_LexicalNegation(g_UBNFAST_2e_LexicalNegation),
g_UBNFAST_2e_LexicalXidIdentifier(g_UBNFAST_2e_LexicalXidIdentifier),
g_UBNFAST_2e_LexicalReference(g_UBNFAST_2e_LexicalReference),
g_UBNFAST_2e_UntilExpression(g_UBNFAST_2e_UntilExpression),
g_UBNFAST_2e_NegationExpression(g_UBNFAST_2e_NegationExpression),
g_UBNFAST_2e_LookaheadExpression(g_UBNFAST_2e_LookaheadExpression),
g_UBNFAST_2e_NegativeLookaheadExpression(g_UBNFAST_2e_NegativeLookaheadExpression),
g_UBNFAST_2e_CharRangeExpression(g_UBNFAST_2e_CharRangeExpression),
g_UBNFAST_2e_CIExpression(g_UBNFAST_2e_CIExpression),
g_UBNFAST_2e_AdapterExpression(g_UBNFAST_2e_AdapterExpression),
g_UBNFAST_2e_AnyExpression(g_UBNFAST_2e_AnyExpression),
g_UBNFAST_2e_EofExpression(g_UBNFAST_2e_EofExpression),
g_UBNFAST_2e_EmptyExpression(g_UBNFAST_2e_EmptyExpression),
g_UBNFAST_2e_RuleDecl(g_UBNFAST_2e_RuleDecl),
g_UBNFAST_2e_RootAnnotation(g_UBNFAST_2e_RootAnnotation),
g_UBNFAST_2e_MappingAnnotation(g_UBNFAST_2e_MappingAnnotation),
g_UBNFAST_2e_EvalAnnotation(g_UBNFAST_2e_EvalAnnotation),
g_UBNFAST_2e_EvalParam(g_UBNFAST_2e_EvalParam),
g_UBNFAST_2e_WhitespaceAnnotation(g_UBNFAST_2e_WhitespaceAnnotation),
g_UBNFAST_2e_LexicalContextAnnotation(g_UBNFAST_2e_LexicalContextAnnotation),
g_UBNFAST_2e_InterleaveAnnotation(g_UBNFAST_2e_InterleaveAnnotation),
g_UBNFAST_2e_BackrefAnnotation(g_UBNFAST_2e_BackrefAnnotation),
g_UBNFAST_2e_ScopeTreeAnnotation(g_UBNFAST_2e_ScopeTreeAnnotation),
g_UBNFAST_2e_DeclaresAnnotation(g_UBNFAST_2e_DeclaresAnnotation),
g_UBNFAST_2e_CatalogAnnotation(g_UBNFAST_2e_CatalogAnnotation),
g_UBNFAST_2e_LeftAssocAnnotation(g_UBNFAST_2e_LeftAssocAnnotation),
g_UBNFAST_2e_RightAssocAnnotation(g_UBNFAST_2e_RightAssocAnnotation),
g_UBNFAST_2e_LongestChoiceAnnotation(g_UBNFAST_2e_LongestChoiceAnnotation),
g_UBNFAST_2e_UniqueLongestChoiceAnnotation(g_UBNFAST_2e_UniqueLongestChoiceAnnotation),
g_UBNFAST_2e_NamePredicateAnnotation(g_UBNFAST_2e_NamePredicateAnnotation),
g_UBNFAST_2e_PredicateAnnotation(g_UBNFAST_2e_PredicateAnnotation),
g_UBNFAST_2e_PredictiveChoiceAnnotation(g_UBNFAST_2e_PredictiveChoiceAnnotation),
g_UBNFAST_2e_PrecedenceAnnotation(g_UBNFAST_2e_PrecedenceAnnotation),
g_UBNFAST_2e_DocAnnotation(g_UBNFAST_2e_DocAnnotation),
g_UBNFAST_2e_RecoveryAnnotation(g_UBNFAST_2e_RecoveryAnnotation),
g_UBNFAST_2e_SkipAnnotation(g_UBNFAST_2e_SkipAnnotation),
g_UBNFAST_2e_CommonFieldAnnotation(g_UBNFAST_2e_CommonFieldAnnotation),
g_UBNFAST_2e_EnumAnnotation(g_UBNFAST_2e_EnumAnnotation),
g_UBNFAST_2e_SimpleAnnotation(g_UBNFAST_2e_SimpleAnnotation),
g_UBNFAST_2e_ChoiceBody(g_UBNFAST_2e_ChoiceBody),
g_UBNFAST_2e_SequenceBody(g_UBNFAST_2e_SequenceBody),
g_UBNFAST_2e_AnnotatedElement(g_UBNFAST_2e_AnnotatedElement),
g_UBNFAST_2e_BoundedQuantifier(g_UBNFAST_2e_BoundedQuantifier),
g_UBNFAST_2e_OwnedCaptureElement(g_UBNFAST_2e_OwnedCaptureElement),
g_UBNFAST_2e_ReplayElement(g_UBNFAST_2e_ReplayElement),
g_UBNFAST_2e_CaptureScopeElement(g_UBNFAST_2e_CaptureScopeElement),
g_UBNFAST_2e_CommitElement(g_UBNFAST_2e_CommitElement),
g_UBNFAST_2e_LabelElement(g_UBNFAST_2e_LabelElement),
g_UBNFAST_2e_CatchElement(g_UBNFAST_2e_CatchElement),
g_UBNFAST_2e_GroupElement(g_UBNFAST_2e_GroupElement),
g_UBNFAST_2e_OptionalElement(g_UBNFAST_2e_OptionalElement),
g_UBNFAST_2e_RepeatElement(g_UBNFAST_2e_RepeatElement),
g_UBNFAST_2e_ErrorElement(g_UBNFAST_2e_ErrorElement),
g_UBNFAST_2e_TerminalElement(g_UBNFAST_2e_TerminalElement),
g_UBNFAST_2e_RuleRefElement(g_UBNFAST_2e_RuleRefElement),
g_UBNFAST_2e_TypeofElement(g_UBNFAST_2e_TypeofElement),
g_UBNFAST_2e_DottedIdentifier(g_UBNFAST_2e_DottedIdentifier),
}
pub type g_UBNFAST = Ast;
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_UBNFFile { pub span:Span, pub node_id:usize,
pub g_grammars: Vec<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_ImportDecl { pub span:Span, pub node_id:usize,
pub g_alias: String,
pub g_path: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_GrammarDecl { pub span:Span, pub node_id:usize,
pub g_name: String,
pub g_imports: Vec<Ast>,
pub g_settings: Vec<Ast>,
pub g_tokens: Vec<Ast>,
pub g_rules: Vec<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_GlobalSetting { pub span:Span, pub node_id:usize,
pub g_key: String,
pub g_value: Box<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_StringSettingValue { pub span:Span, pub node_id:usize,
pub g_value: Box<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_BlockSettingValue { pub span:Span, pub node_id:usize,
pub g_entries: Vec<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_KeyValuePair { pub span:Span, pub node_id:usize,
pub g_key: String,
pub g_value: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_TokenDecl { pub span:Span, pub node_id:usize,
pub g_name: String,
pub g_value: Box<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_DeclarativeTokenValue { pub span:Span, pub node_id:usize,
pub g_source: Box<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_LexicalChoice { pub span:Span, pub node_id:usize,
pub g_alternatives: Vec<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_LexicalSequence { pub span:Span, pub node_id:usize,
pub g_elements: Vec<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_LexicalElement { pub span:Span, pub node_id:usize,
pub g_atom: Box<Ast>,
pub g_postfix: Option<String>,
pub g_bounds: Option<Box<Ast>>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_LexicalLiteral { pub span:Span, pub node_id:usize,
pub g_value: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_LexicalGroup { pub span:Span, pub node_id:usize,
pub g_body: Box<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_LexicalOptional { pub span:Span, pub node_id:usize,
pub g_body: Box<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_LexicalRepeat { pub span:Span, pub node_id:usize,
pub g_body: Box<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_LexicalLookahead { pub span:Span, pub node_id:usize,
pub g_body: Box<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_LexicalNegativeLookahead { pub span:Span, pub node_id:usize,
pub g_body: Box<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_LexicalCapture { pub span:Span, pub node_id:usize,
pub g_name: String,
pub g_body: Box<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_LexicalSameAs { pub span:Span, pub node_id:usize,
pub g_name: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_LexicalRange { pub span:Span, pub node_id:usize,
pub g_min: String,
pub g_max: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_LexicalNegation { pub span:Span, pub node_id:usize,
pub g_chars: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_LexicalXidIdentifier { pub span:Span, pub node_id:usize,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_LexicalReference { pub span:Span, pub node_id:usize,
pub g_name: Box<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_UntilExpression { pub span:Span, pub node_id:usize,
pub g_terminator: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_NegationExpression { pub span:Span, pub node_id:usize,
pub g_chars: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_LookaheadExpression { pub span:Span, pub node_id:usize,
pub g_pattern: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_NegativeLookaheadExpression { pub span:Span, pub node_id:usize,
pub g_pattern: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_CharRangeExpression { pub span:Span, pub node_id:usize,
pub g_min: String,
pub g_max: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_CIExpression { pub span:Span, pub node_id:usize,
pub g_word: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_AdapterExpression { pub span:Span, pub node_id:usize,
pub g_id: String,
pub g_version: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_AnyExpression { pub span:Span, pub node_id:usize,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_EofExpression { pub span:Span, pub node_id:usize,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_EmptyExpression { pub span:Span, pub node_id:usize,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_RuleDecl { pub span:Span, pub node_id:usize,
pub g_annotations: Vec<Ast>,
pub g_name: String,
pub g_body: Box<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_RootAnnotation { pub span:Span, pub node_id:usize,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_MappingAnnotation { pub span:Span, pub node_id:usize,
pub g_className: Box<Ast>,
pub g_paramNames: Vec<String>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_EvalAnnotation { pub span:Span, pub node_id:usize,
pub g_kind: String,
pub g_params: Vec<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_EvalParam { pub span:Span, pub node_id:usize,
pub g_key: String,
pub g_value: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_WhitespaceAnnotation { pub span:Span, pub node_id:usize,
pub g_style: Option<String>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_LexicalContextAnnotation { pub span:Span, pub node_id:usize,
pub g_tokens: Vec<String>,
pub g_literals: Vec<String>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_InterleaveAnnotation { pub span:Span, pub node_id:usize,
pub g_profile: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_BackrefAnnotation { pub span:Span, pub node_id:usize,
pub g_name: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_ScopeTreeAnnotation { pub span:Span, pub node_id:usize,
pub g_mode: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_DeclaresAnnotation { pub span:Span, pub node_id:usize,
pub g_symbol: String,
pub g_description: Option<String>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_CatalogAnnotation { pub span:Span, pub node_id:usize,
pub g_context: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_LeftAssocAnnotation { pub span:Span, pub node_id:usize,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_RightAssocAnnotation { pub span:Span, pub node_id:usize,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_LongestChoiceAnnotation { pub span:Span, pub node_id:usize,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_UniqueLongestChoiceAnnotation { pub span:Span, pub node_id:usize,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_NamePredicateAnnotation { pub span:Span, pub node_id:usize,
pub g_snapshot: String,
pub g_version: String,
pub g_name: String,
pub g_kind: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_PredicateAnnotation { pub span:Span, pub node_id:usize,
pub g_name: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_PredictiveChoiceAnnotation { pub span:Span, pub node_id:usize,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_PrecedenceAnnotation { pub span:Span, pub node_id:usize,
pub g_level: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_DocAnnotation { pub span:Span, pub node_id:usize,
pub g_text: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_RecoveryAnnotation { pub span:Span, pub node_id:usize,
pub g_mode: Option<String>,
pub g_syncTokens: Option<String>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_SkipAnnotation { pub span:Span, pub node_id:usize,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_CommonFieldAnnotation { pub span:Span, pub node_id:usize,
pub g_fieldNames: Vec<String>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_EnumAnnotation { pub span:Span, pub node_id:usize,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_SimpleAnnotation { pub span:Span, pub node_id:usize,
pub g_name: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_ChoiceBody { pub span:Span, pub node_id:usize,
pub g_alternatives: Vec<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_SequenceBody { pub span:Span, pub node_id:usize,
pub g_elements: Vec<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_AnnotatedElement { pub span:Span, pub node_id:usize,
pub g_element: Box<Ast>,
pub g_postfix: Option<String>,
pub g_bounds: Option<Box<Ast>>,
pub g_separator: Option<Box<Ast>>,
pub g_captureName: Option<String>,
pub g_typeofConstraint: Option<Box<Ast>>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_BoundedQuantifier { pub span:Span, pub node_id:usize,
pub g_min: String,
pub g_open: Option<String>,
pub g_max: Option<String>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_OwnedCaptureElement { pub span:Span, pub node_id:usize,
pub g_name: String,
pub g_body: Box<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_ReplayElement { pub span:Span, pub node_id:usize,
pub g_name: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_CaptureScopeElement { pub span:Span, pub node_id:usize,
pub g_body: Box<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_CommitElement { pub span:Span, pub node_id:usize,
pub g_body: Box<Ast>,
pub g_message: Option<String>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_LabelElement { pub span:Span, pub node_id:usize,
pub g_label: String,
pub g_body: Box<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_CatchElement { pub span:Span, pub node_id:usize,
pub g_body: Box<Ast>,
pub g_alternative: Box<Ast>,
pub g_labels: Vec<String>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_GroupElement { pub span:Span, pub node_id:usize,
pub g_body: Box<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_OptionalElement { pub span:Span, pub node_id:usize,
pub g_body: Box<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_RepeatElement { pub span:Span, pub node_id:usize,
pub g_body: Box<Ast>,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_ErrorElement { pub span:Span, pub node_id:usize,
pub g_message: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_TerminalElement { pub span:Span, pub node_id:usize,
pub g_value: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_RuleRefElement { pub span:Span, pub node_id:usize,
pub g_namespace: Vec<String>,
pub g_name: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_TypeofElement { pub span:Span, pub node_id:usize,
pub g_captureName: String,
}
#[derive(Clone,Debug,PartialEq)] pub struct g_UBNFAST_2e_DottedIdentifier { pub span:Span, pub node_id:usize,
pub g_parts: Vec<String>,
}
impl Ast { pub fn span(&self)->Option<Span> { match self {Self::Text(_)|Self::Null=>None,
Self::g_UBNFAST_2e_UBNFFile(node)=>Some(node.span),
Self::g_UBNFAST_2e_ImportDecl(node)=>Some(node.span),
Self::g_UBNFAST_2e_GrammarDecl(node)=>Some(node.span),
Self::g_UBNFAST_2e_GlobalSetting(node)=>Some(node.span),
Self::g_UBNFAST_2e_StringSettingValue(node)=>Some(node.span),
Self::g_UBNFAST_2e_BlockSettingValue(node)=>Some(node.span),
Self::g_UBNFAST_2e_KeyValuePair(node)=>Some(node.span),
Self::g_UBNFAST_2e_TokenDecl(node)=>Some(node.span),
Self::g_UBNFAST_2e_DeclarativeTokenValue(node)=>Some(node.span),
Self::g_UBNFAST_2e_LexicalChoice(node)=>Some(node.span),
Self::g_UBNFAST_2e_LexicalSequence(node)=>Some(node.span),
Self::g_UBNFAST_2e_LexicalElement(node)=>Some(node.span),
Self::g_UBNFAST_2e_LexicalLiteral(node)=>Some(node.span),
Self::g_UBNFAST_2e_LexicalGroup(node)=>Some(node.span),
Self::g_UBNFAST_2e_LexicalOptional(node)=>Some(node.span),
Self::g_UBNFAST_2e_LexicalRepeat(node)=>Some(node.span),
Self::g_UBNFAST_2e_LexicalLookahead(node)=>Some(node.span),
Self::g_UBNFAST_2e_LexicalNegativeLookahead(node)=>Some(node.span),
Self::g_UBNFAST_2e_LexicalCapture(node)=>Some(node.span),
Self::g_UBNFAST_2e_LexicalSameAs(node)=>Some(node.span),
Self::g_UBNFAST_2e_LexicalRange(node)=>Some(node.span),
Self::g_UBNFAST_2e_LexicalNegation(node)=>Some(node.span),
Self::g_UBNFAST_2e_LexicalXidIdentifier(node)=>Some(node.span),
Self::g_UBNFAST_2e_LexicalReference(node)=>Some(node.span),
Self::g_UBNFAST_2e_UntilExpression(node)=>Some(node.span),
Self::g_UBNFAST_2e_NegationExpression(node)=>Some(node.span),
Self::g_UBNFAST_2e_LookaheadExpression(node)=>Some(node.span),
Self::g_UBNFAST_2e_NegativeLookaheadExpression(node)=>Some(node.span),
Self::g_UBNFAST_2e_CharRangeExpression(node)=>Some(node.span),
Self::g_UBNFAST_2e_CIExpression(node)=>Some(node.span),
Self::g_UBNFAST_2e_AdapterExpression(node)=>Some(node.span),
Self::g_UBNFAST_2e_AnyExpression(node)=>Some(node.span),
Self::g_UBNFAST_2e_EofExpression(node)=>Some(node.span),
Self::g_UBNFAST_2e_EmptyExpression(node)=>Some(node.span),
Self::g_UBNFAST_2e_RuleDecl(node)=>Some(node.span),
Self::g_UBNFAST_2e_RootAnnotation(node)=>Some(node.span),
Self::g_UBNFAST_2e_MappingAnnotation(node)=>Some(node.span),
Self::g_UBNFAST_2e_EvalAnnotation(node)=>Some(node.span),
Self::g_UBNFAST_2e_EvalParam(node)=>Some(node.span),
Self::g_UBNFAST_2e_WhitespaceAnnotation(node)=>Some(node.span),
Self::g_UBNFAST_2e_LexicalContextAnnotation(node)=>Some(node.span),
Self::g_UBNFAST_2e_InterleaveAnnotation(node)=>Some(node.span),
Self::g_UBNFAST_2e_BackrefAnnotation(node)=>Some(node.span),
Self::g_UBNFAST_2e_ScopeTreeAnnotation(node)=>Some(node.span),
Self::g_UBNFAST_2e_DeclaresAnnotation(node)=>Some(node.span),
Self::g_UBNFAST_2e_CatalogAnnotation(node)=>Some(node.span),
Self::g_UBNFAST_2e_LeftAssocAnnotation(node)=>Some(node.span),
Self::g_UBNFAST_2e_RightAssocAnnotation(node)=>Some(node.span),
Self::g_UBNFAST_2e_LongestChoiceAnnotation(node)=>Some(node.span),
Self::g_UBNFAST_2e_UniqueLongestChoiceAnnotation(node)=>Some(node.span),
Self::g_UBNFAST_2e_NamePredicateAnnotation(node)=>Some(node.span),
Self::g_UBNFAST_2e_PredicateAnnotation(node)=>Some(node.span),
Self::g_UBNFAST_2e_PredictiveChoiceAnnotation(node)=>Some(node.span),
Self::g_UBNFAST_2e_PrecedenceAnnotation(node)=>Some(node.span),
Self::g_UBNFAST_2e_DocAnnotation(node)=>Some(node.span),
Self::g_UBNFAST_2e_RecoveryAnnotation(node)=>Some(node.span),
Self::g_UBNFAST_2e_SkipAnnotation(node)=>Some(node.span),
Self::g_UBNFAST_2e_CommonFieldAnnotation(node)=>Some(node.span),
Self::g_UBNFAST_2e_EnumAnnotation(node)=>Some(node.span),
Self::g_UBNFAST_2e_SimpleAnnotation(node)=>Some(node.span),
Self::g_UBNFAST_2e_ChoiceBody(node)=>Some(node.span),
Self::g_UBNFAST_2e_SequenceBody(node)=>Some(node.span),
Self::g_UBNFAST_2e_AnnotatedElement(node)=>Some(node.span),
Self::g_UBNFAST_2e_BoundedQuantifier(node)=>Some(node.span),
Self::g_UBNFAST_2e_OwnedCaptureElement(node)=>Some(node.span),
Self::g_UBNFAST_2e_ReplayElement(node)=>Some(node.span),
Self::g_UBNFAST_2e_CaptureScopeElement(node)=>Some(node.span),
Self::g_UBNFAST_2e_CommitElement(node)=>Some(node.span),
Self::g_UBNFAST_2e_LabelElement(node)=>Some(node.span),
Self::g_UBNFAST_2e_CatchElement(node)=>Some(node.span),
Self::g_UBNFAST_2e_GroupElement(node)=>Some(node.span),
Self::g_UBNFAST_2e_OptionalElement(node)=>Some(node.span),
Self::g_UBNFAST_2e_RepeatElement(node)=>Some(node.span),
Self::g_UBNFAST_2e_ErrorElement(node)=>Some(node.span),
Self::g_UBNFAST_2e_TerminalElement(node)=>Some(node.span),
Self::g_UBNFAST_2e_RuleRefElement(node)=>Some(node.span),
Self::g_UBNFAST_2e_TypeofElement(node)=>Some(node.span),
Self::g_UBNFAST_2e_DottedIdentifier(node)=>Some(node.span),
}}
pub fn type_name(&self)->&'static str { match self {Self::Text(_)=>"text",Self::Null=>"null",
Self::g_UBNFAST_2e_UBNFFile(_)=>"UBNFFile",
Self::g_UBNFAST_2e_ImportDecl(_)=>"ImportDecl",
Self::g_UBNFAST_2e_GrammarDecl(_)=>"GrammarDecl",
Self::g_UBNFAST_2e_GlobalSetting(_)=>"GlobalSetting",
Self::g_UBNFAST_2e_StringSettingValue(_)=>"StringSettingValue",
Self::g_UBNFAST_2e_BlockSettingValue(_)=>"BlockSettingValue",
Self::g_UBNFAST_2e_KeyValuePair(_)=>"KeyValuePair",
Self::g_UBNFAST_2e_TokenDecl(_)=>"TokenDecl",
Self::g_UBNFAST_2e_DeclarativeTokenValue(_)=>"DeclarativeTokenValue",
Self::g_UBNFAST_2e_LexicalChoice(_)=>"LexicalChoice",
Self::g_UBNFAST_2e_LexicalSequence(_)=>"LexicalSequence",
Self::g_UBNFAST_2e_LexicalElement(_)=>"LexicalElement",
Self::g_UBNFAST_2e_LexicalLiteral(_)=>"LexicalLiteral",
Self::g_UBNFAST_2e_LexicalGroup(_)=>"LexicalGroup",
Self::g_UBNFAST_2e_LexicalOptional(_)=>"LexicalOptional",
Self::g_UBNFAST_2e_LexicalRepeat(_)=>"LexicalRepeat",
Self::g_UBNFAST_2e_LexicalLookahead(_)=>"LexicalLookahead",
Self::g_UBNFAST_2e_LexicalNegativeLookahead(_)=>"LexicalNegativeLookahead",
Self::g_UBNFAST_2e_LexicalCapture(_)=>"LexicalCapture",
Self::g_UBNFAST_2e_LexicalSameAs(_)=>"LexicalSameAs",
Self::g_UBNFAST_2e_LexicalRange(_)=>"LexicalRange",
Self::g_UBNFAST_2e_LexicalNegation(_)=>"LexicalNegation",
Self::g_UBNFAST_2e_LexicalXidIdentifier(_)=>"LexicalXidIdentifier",
Self::g_UBNFAST_2e_LexicalReference(_)=>"LexicalReference",
Self::g_UBNFAST_2e_UntilExpression(_)=>"UntilExpression",
Self::g_UBNFAST_2e_NegationExpression(_)=>"NegationExpression",
Self::g_UBNFAST_2e_LookaheadExpression(_)=>"LookaheadExpression",
Self::g_UBNFAST_2e_NegativeLookaheadExpression(_)=>"NegativeLookaheadExpression",
Self::g_UBNFAST_2e_CharRangeExpression(_)=>"CharRangeExpression",
Self::g_UBNFAST_2e_CIExpression(_)=>"CIExpression",
Self::g_UBNFAST_2e_AdapterExpression(_)=>"AdapterExpression",
Self::g_UBNFAST_2e_AnyExpression(_)=>"AnyExpression",
Self::g_UBNFAST_2e_EofExpression(_)=>"EofExpression",
Self::g_UBNFAST_2e_EmptyExpression(_)=>"EmptyExpression",
Self::g_UBNFAST_2e_RuleDecl(_)=>"RuleDecl",
Self::g_UBNFAST_2e_RootAnnotation(_)=>"RootAnnotation",
Self::g_UBNFAST_2e_MappingAnnotation(_)=>"MappingAnnotation",
Self::g_UBNFAST_2e_EvalAnnotation(_)=>"EvalAnnotation",
Self::g_UBNFAST_2e_EvalParam(_)=>"EvalParam",
Self::g_UBNFAST_2e_WhitespaceAnnotation(_)=>"WhitespaceAnnotation",
Self::g_UBNFAST_2e_LexicalContextAnnotation(_)=>"LexicalContextAnnotation",
Self::g_UBNFAST_2e_InterleaveAnnotation(_)=>"InterleaveAnnotation",
Self::g_UBNFAST_2e_BackrefAnnotation(_)=>"BackrefAnnotation",
Self::g_UBNFAST_2e_ScopeTreeAnnotation(_)=>"ScopeTreeAnnotation",
Self::g_UBNFAST_2e_DeclaresAnnotation(_)=>"DeclaresAnnotation",
Self::g_UBNFAST_2e_CatalogAnnotation(_)=>"CatalogAnnotation",
Self::g_UBNFAST_2e_LeftAssocAnnotation(_)=>"LeftAssocAnnotation",
Self::g_UBNFAST_2e_RightAssocAnnotation(_)=>"RightAssocAnnotation",
Self::g_UBNFAST_2e_LongestChoiceAnnotation(_)=>"LongestChoiceAnnotation",
Self::g_UBNFAST_2e_UniqueLongestChoiceAnnotation(_)=>"UniqueLongestChoiceAnnotation",
Self::g_UBNFAST_2e_NamePredicateAnnotation(_)=>"NamePredicateAnnotation",
Self::g_UBNFAST_2e_PredicateAnnotation(_)=>"PredicateAnnotation",
Self::g_UBNFAST_2e_PredictiveChoiceAnnotation(_)=>"PredictiveChoiceAnnotation",
Self::g_UBNFAST_2e_PrecedenceAnnotation(_)=>"PrecedenceAnnotation",
Self::g_UBNFAST_2e_DocAnnotation(_)=>"DocAnnotation",
Self::g_UBNFAST_2e_RecoveryAnnotation(_)=>"RecoveryAnnotation",
Self::g_UBNFAST_2e_SkipAnnotation(_)=>"SkipAnnotation",
Self::g_UBNFAST_2e_CommonFieldAnnotation(_)=>"CommonFieldAnnotation",
Self::g_UBNFAST_2e_EnumAnnotation(_)=>"EnumAnnotation",
Self::g_UBNFAST_2e_SimpleAnnotation(_)=>"SimpleAnnotation",
Self::g_UBNFAST_2e_ChoiceBody(_)=>"ChoiceBody",
Self::g_UBNFAST_2e_SequenceBody(_)=>"SequenceBody",
Self::g_UBNFAST_2e_AnnotatedElement(_)=>"AnnotatedElement",
Self::g_UBNFAST_2e_BoundedQuantifier(_)=>"BoundedQuantifier",
Self::g_UBNFAST_2e_OwnedCaptureElement(_)=>"OwnedCaptureElement",
Self::g_UBNFAST_2e_ReplayElement(_)=>"ReplayElement",
Self::g_UBNFAST_2e_CaptureScopeElement(_)=>"CaptureScopeElement",
Self::g_UBNFAST_2e_CommitElement(_)=>"CommitElement",
Self::g_UBNFAST_2e_LabelElement(_)=>"LabelElement",
Self::g_UBNFAST_2e_CatchElement(_)=>"CatchElement",
Self::g_UBNFAST_2e_GroupElement(_)=>"GroupElement",
Self::g_UBNFAST_2e_OptionalElement(_)=>"OptionalElement",
Self::g_UBNFAST_2e_RepeatElement(_)=>"RepeatElement",
Self::g_UBNFAST_2e_ErrorElement(_)=>"ErrorElement",
Self::g_UBNFAST_2e_TerminalElement(_)=>"TerminalElement",
Self::g_UBNFAST_2e_RuleRefElement(_)=>"RuleRefElement",
Self::g_UBNFAST_2e_TypeofElement(_)=>"TypeofElement",
Self::g_UBNFAST_2e_DottedIdentifier(_)=>"DottedIdentifier",
}}
pub fn type_id(&self)->&'static str {match self {Self::Text(_)=>"text",Self::Null=>"null",
Self::g_UBNFAST_2e_UBNFFile(_)=>"UBNFAST.UBNFFile",
Self::g_UBNFAST_2e_ImportDecl(_)=>"UBNFAST.ImportDecl",
Self::g_UBNFAST_2e_GrammarDecl(_)=>"UBNFAST.GrammarDecl",
Self::g_UBNFAST_2e_GlobalSetting(_)=>"UBNFAST.GlobalSetting",
Self::g_UBNFAST_2e_StringSettingValue(_)=>"UBNFAST.StringSettingValue",
Self::g_UBNFAST_2e_BlockSettingValue(_)=>"UBNFAST.BlockSettingValue",
Self::g_UBNFAST_2e_KeyValuePair(_)=>"UBNFAST.KeyValuePair",
Self::g_UBNFAST_2e_TokenDecl(_)=>"UBNFAST.TokenDecl",
Self::g_UBNFAST_2e_DeclarativeTokenValue(_)=>"UBNFAST.DeclarativeTokenValue",
Self::g_UBNFAST_2e_LexicalChoice(_)=>"UBNFAST.LexicalChoice",
Self::g_UBNFAST_2e_LexicalSequence(_)=>"UBNFAST.LexicalSequence",
Self::g_UBNFAST_2e_LexicalElement(_)=>"UBNFAST.LexicalElement",
Self::g_UBNFAST_2e_LexicalLiteral(_)=>"UBNFAST.LexicalLiteral",
Self::g_UBNFAST_2e_LexicalGroup(_)=>"UBNFAST.LexicalGroup",
Self::g_UBNFAST_2e_LexicalOptional(_)=>"UBNFAST.LexicalOptional",
Self::g_UBNFAST_2e_LexicalRepeat(_)=>"UBNFAST.LexicalRepeat",
Self::g_UBNFAST_2e_LexicalLookahead(_)=>"UBNFAST.LexicalLookahead",
Self::g_UBNFAST_2e_LexicalNegativeLookahead(_)=>"UBNFAST.LexicalNegativeLookahead",
Self::g_UBNFAST_2e_LexicalCapture(_)=>"UBNFAST.LexicalCapture",
Self::g_UBNFAST_2e_LexicalSameAs(_)=>"UBNFAST.LexicalSameAs",
Self::g_UBNFAST_2e_LexicalRange(_)=>"UBNFAST.LexicalRange",
Self::g_UBNFAST_2e_LexicalNegation(_)=>"UBNFAST.LexicalNegation",
Self::g_UBNFAST_2e_LexicalXidIdentifier(_)=>"UBNFAST.LexicalXidIdentifier",
Self::g_UBNFAST_2e_LexicalReference(_)=>"UBNFAST.LexicalReference",
Self::g_UBNFAST_2e_UntilExpression(_)=>"UBNFAST.UntilExpression",
Self::g_UBNFAST_2e_NegationExpression(_)=>"UBNFAST.NegationExpression",
Self::g_UBNFAST_2e_LookaheadExpression(_)=>"UBNFAST.LookaheadExpression",
Self::g_UBNFAST_2e_NegativeLookaheadExpression(_)=>"UBNFAST.NegativeLookaheadExpression",
Self::g_UBNFAST_2e_CharRangeExpression(_)=>"UBNFAST.CharRangeExpression",
Self::g_UBNFAST_2e_CIExpression(_)=>"UBNFAST.CIExpression",
Self::g_UBNFAST_2e_AdapterExpression(_)=>"UBNFAST.AdapterExpression",
Self::g_UBNFAST_2e_AnyExpression(_)=>"UBNFAST.AnyExpression",
Self::g_UBNFAST_2e_EofExpression(_)=>"UBNFAST.EofExpression",
Self::g_UBNFAST_2e_EmptyExpression(_)=>"UBNFAST.EmptyExpression",
Self::g_UBNFAST_2e_RuleDecl(_)=>"UBNFAST.RuleDecl",
Self::g_UBNFAST_2e_RootAnnotation(_)=>"UBNFAST.RootAnnotation",
Self::g_UBNFAST_2e_MappingAnnotation(_)=>"UBNFAST.MappingAnnotation",
Self::g_UBNFAST_2e_EvalAnnotation(_)=>"UBNFAST.EvalAnnotation",
Self::g_UBNFAST_2e_EvalParam(_)=>"UBNFAST.EvalParam",
Self::g_UBNFAST_2e_WhitespaceAnnotation(_)=>"UBNFAST.WhitespaceAnnotation",
Self::g_UBNFAST_2e_LexicalContextAnnotation(_)=>"UBNFAST.LexicalContextAnnotation",
Self::g_UBNFAST_2e_InterleaveAnnotation(_)=>"UBNFAST.InterleaveAnnotation",
Self::g_UBNFAST_2e_BackrefAnnotation(_)=>"UBNFAST.BackrefAnnotation",
Self::g_UBNFAST_2e_ScopeTreeAnnotation(_)=>"UBNFAST.ScopeTreeAnnotation",
Self::g_UBNFAST_2e_DeclaresAnnotation(_)=>"UBNFAST.DeclaresAnnotation",
Self::g_UBNFAST_2e_CatalogAnnotation(_)=>"UBNFAST.CatalogAnnotation",
Self::g_UBNFAST_2e_LeftAssocAnnotation(_)=>"UBNFAST.LeftAssocAnnotation",
Self::g_UBNFAST_2e_RightAssocAnnotation(_)=>"UBNFAST.RightAssocAnnotation",
Self::g_UBNFAST_2e_LongestChoiceAnnotation(_)=>"UBNFAST.LongestChoiceAnnotation",
Self::g_UBNFAST_2e_UniqueLongestChoiceAnnotation(_)=>"UBNFAST.UniqueLongestChoiceAnnotation",
Self::g_UBNFAST_2e_NamePredicateAnnotation(_)=>"UBNFAST.NamePredicateAnnotation",
Self::g_UBNFAST_2e_PredicateAnnotation(_)=>"UBNFAST.PredicateAnnotation",
Self::g_UBNFAST_2e_PredictiveChoiceAnnotation(_)=>"UBNFAST.PredictiveChoiceAnnotation",
Self::g_UBNFAST_2e_PrecedenceAnnotation(_)=>"UBNFAST.PrecedenceAnnotation",
Self::g_UBNFAST_2e_DocAnnotation(_)=>"UBNFAST.DocAnnotation",
Self::g_UBNFAST_2e_RecoveryAnnotation(_)=>"UBNFAST.RecoveryAnnotation",
Self::g_UBNFAST_2e_SkipAnnotation(_)=>"UBNFAST.SkipAnnotation",
Self::g_UBNFAST_2e_CommonFieldAnnotation(_)=>"UBNFAST.CommonFieldAnnotation",
Self::g_UBNFAST_2e_EnumAnnotation(_)=>"UBNFAST.EnumAnnotation",
Self::g_UBNFAST_2e_SimpleAnnotation(_)=>"UBNFAST.SimpleAnnotation",
Self::g_UBNFAST_2e_ChoiceBody(_)=>"UBNFAST.ChoiceBody",
Self::g_UBNFAST_2e_SequenceBody(_)=>"UBNFAST.SequenceBody",
Self::g_UBNFAST_2e_AnnotatedElement(_)=>"UBNFAST.AnnotatedElement",
Self::g_UBNFAST_2e_BoundedQuantifier(_)=>"UBNFAST.BoundedQuantifier",
Self::g_UBNFAST_2e_OwnedCaptureElement(_)=>"UBNFAST.OwnedCaptureElement",
Self::g_UBNFAST_2e_ReplayElement(_)=>"UBNFAST.ReplayElement",
Self::g_UBNFAST_2e_CaptureScopeElement(_)=>"UBNFAST.CaptureScopeElement",
Self::g_UBNFAST_2e_CommitElement(_)=>"UBNFAST.CommitElement",
Self::g_UBNFAST_2e_LabelElement(_)=>"UBNFAST.LabelElement",
Self::g_UBNFAST_2e_CatchElement(_)=>"UBNFAST.CatchElement",
Self::g_UBNFAST_2e_GroupElement(_)=>"UBNFAST.GroupElement",
Self::g_UBNFAST_2e_OptionalElement(_)=>"UBNFAST.OptionalElement",
Self::g_UBNFAST_2e_RepeatElement(_)=>"UBNFAST.RepeatElement",
Self::g_UBNFAST_2e_ErrorElement(_)=>"UBNFAST.ErrorElement",
Self::g_UBNFAST_2e_TerminalElement(_)=>"UBNFAST.TerminalElement",
Self::g_UBNFAST_2e_RuleRefElement(_)=>"UBNFAST.RuleRefElement",
Self::g_UBNFAST_2e_TypeofElement(_)=>"UBNFAST.TypeofElement",
Self::g_UBNFAST_2e_DottedIdentifier(_)=>"UBNFAST.DottedIdentifier",
}}
#[cfg(feature="json")] pub fn canonical_value(&self)->serde_json::Value { match self { Self::Text(value)=>serde_json::Value::String(value.clone()),Self::Null=>serde_json::Value::Null,
Self::g_UBNFAST_2e_UBNFFile(node)=>serde_json::json!({"fields":{
"grammars":node.g_grammars.iter().map(Ast::canonical_value).collect::<Vec<_>>(),
},"span":node.span,"type":"UBNFFile"}),
Self::g_UBNFAST_2e_ImportDecl(node)=>serde_json::json!({"fields":{
"alias":node.g_alias,
"path":node.g_path,
},"span":node.span,"type":"ImportDecl"}),
Self::g_UBNFAST_2e_GrammarDecl(node)=>serde_json::json!({"fields":{
"imports":node.g_imports.iter().map(Ast::canonical_value).collect::<Vec<_>>(),
"name":node.g_name,
"rules":node.g_rules.iter().map(Ast::canonical_value).collect::<Vec<_>>(),
"settings":node.g_settings.iter().map(Ast::canonical_value).collect::<Vec<_>>(),
"tokens":node.g_tokens.iter().map(Ast::canonical_value).collect::<Vec<_>>(),
},"span":node.span,"type":"GrammarDecl"}),
Self::g_UBNFAST_2e_GlobalSetting(node)=>serde_json::json!({"fields":{
"key":node.g_key,
"value":node.g_value.canonical_value(),
},"span":node.span,"type":"GlobalSetting"}),
Self::g_UBNFAST_2e_StringSettingValue(node)=>serde_json::json!({"fields":{
"value":node.g_value.canonical_value(),
},"span":node.span,"type":"StringSettingValue"}),
Self::g_UBNFAST_2e_BlockSettingValue(node)=>serde_json::json!({"fields":{
"entries":node.g_entries.iter().map(Ast::canonical_value).collect::<Vec<_>>(),
},"span":node.span,"type":"BlockSettingValue"}),
Self::g_UBNFAST_2e_KeyValuePair(node)=>serde_json::json!({"fields":{
"key":node.g_key,
"value":node.g_value,
},"span":node.span,"type":"KeyValuePair"}),
Self::g_UBNFAST_2e_TokenDecl(node)=>serde_json::json!({"fields":{
"name":node.g_name,
"value":node.g_value.canonical_value(),
},"span":node.span,"type":"TokenDecl"}),
Self::g_UBNFAST_2e_DeclarativeTokenValue(node)=>serde_json::json!({"fields":{
"source":node.g_source.canonical_value(),
},"span":node.span,"type":"DeclarativeTokenValue"}),
Self::g_UBNFAST_2e_LexicalChoice(node)=>serde_json::json!({"fields":{
"alternatives":node.g_alternatives.iter().map(Ast::canonical_value).collect::<Vec<_>>(),
},"span":node.span,"type":"LexicalChoice"}),
Self::g_UBNFAST_2e_LexicalSequence(node)=>serde_json::json!({"fields":{
"elements":node.g_elements.iter().map(Ast::canonical_value).collect::<Vec<_>>(),
},"span":node.span,"type":"LexicalSequence"}),
Self::g_UBNFAST_2e_LexicalElement(node)=>serde_json::json!({"fields":{
"atom":node.g_atom.canonical_value(),
"bounds":node.g_bounds.as_ref().map(|v|v.canonical_value()),
"postfix":node.g_postfix,
},"span":node.span,"type":"LexicalElement"}),
Self::g_UBNFAST_2e_LexicalLiteral(node)=>serde_json::json!({"fields":{
"value":node.g_value,
},"span":node.span,"type":"LexicalLiteral"}),
Self::g_UBNFAST_2e_LexicalGroup(node)=>serde_json::json!({"fields":{
"body":node.g_body.canonical_value(),
},"span":node.span,"type":"LexicalGroup"}),
Self::g_UBNFAST_2e_LexicalOptional(node)=>serde_json::json!({"fields":{
"body":node.g_body.canonical_value(),
},"span":node.span,"type":"LexicalOptional"}),
Self::g_UBNFAST_2e_LexicalRepeat(node)=>serde_json::json!({"fields":{
"body":node.g_body.canonical_value(),
},"span":node.span,"type":"LexicalRepeat"}),
Self::g_UBNFAST_2e_LexicalLookahead(node)=>serde_json::json!({"fields":{
"body":node.g_body.canonical_value(),
},"span":node.span,"type":"LexicalLookahead"}),
Self::g_UBNFAST_2e_LexicalNegativeLookahead(node)=>serde_json::json!({"fields":{
"body":node.g_body.canonical_value(),
},"span":node.span,"type":"LexicalNegativeLookahead"}),
Self::g_UBNFAST_2e_LexicalCapture(node)=>serde_json::json!({"fields":{
"body":node.g_body.canonical_value(),
"name":node.g_name,
},"span":node.span,"type":"LexicalCapture"}),
Self::g_UBNFAST_2e_LexicalSameAs(node)=>serde_json::json!({"fields":{
"name":node.g_name,
},"span":node.span,"type":"LexicalSameAs"}),
Self::g_UBNFAST_2e_LexicalRange(node)=>serde_json::json!({"fields":{
"max":node.g_max,
"min":node.g_min,
},"span":node.span,"type":"LexicalRange"}),
Self::g_UBNFAST_2e_LexicalNegation(node)=>serde_json::json!({"fields":{
"chars":node.g_chars,
},"span":node.span,"type":"LexicalNegation"}),
Self::g_UBNFAST_2e_LexicalXidIdentifier(node)=>serde_json::json!({"fields":{
},"span":node.span,"type":"LexicalXidIdentifier"}),
Self::g_UBNFAST_2e_LexicalReference(node)=>serde_json::json!({"fields":{
"name":node.g_name.canonical_value(),
},"span":node.span,"type":"LexicalReference"}),
Self::g_UBNFAST_2e_UntilExpression(node)=>serde_json::json!({"fields":{
"terminator":node.g_terminator,
},"span":node.span,"type":"UntilExpression"}),
Self::g_UBNFAST_2e_NegationExpression(node)=>serde_json::json!({"fields":{
"chars":node.g_chars,
},"span":node.span,"type":"NegationExpression"}),
Self::g_UBNFAST_2e_LookaheadExpression(node)=>serde_json::json!({"fields":{
"pattern":node.g_pattern,
},"span":node.span,"type":"LookaheadExpression"}),
Self::g_UBNFAST_2e_NegativeLookaheadExpression(node)=>serde_json::json!({"fields":{
"pattern":node.g_pattern,
},"span":node.span,"type":"NegativeLookaheadExpression"}),
Self::g_UBNFAST_2e_CharRangeExpression(node)=>serde_json::json!({"fields":{
"max":node.g_max,
"min":node.g_min,
},"span":node.span,"type":"CharRangeExpression"}),
Self::g_UBNFAST_2e_CIExpression(node)=>serde_json::json!({"fields":{
"word":node.g_word,
},"span":node.span,"type":"CIExpression"}),
Self::g_UBNFAST_2e_AdapterExpression(node)=>serde_json::json!({"fields":{
"id":node.g_id,
"version":node.g_version,
},"span":node.span,"type":"AdapterExpression"}),
Self::g_UBNFAST_2e_AnyExpression(node)=>serde_json::json!({"fields":{
},"span":node.span,"type":"AnyExpression"}),
Self::g_UBNFAST_2e_EofExpression(node)=>serde_json::json!({"fields":{
},"span":node.span,"type":"EofExpression"}),
Self::g_UBNFAST_2e_EmptyExpression(node)=>serde_json::json!({"fields":{
},"span":node.span,"type":"EmptyExpression"}),
Self::g_UBNFAST_2e_RuleDecl(node)=>serde_json::json!({"fields":{
"annotations":node.g_annotations.iter().map(Ast::canonical_value).collect::<Vec<_>>(),
"body":node.g_body.canonical_value(),
"name":node.g_name,
},"span":node.span,"type":"RuleDecl"}),
Self::g_UBNFAST_2e_RootAnnotation(node)=>serde_json::json!({"fields":{
},"span":node.span,"type":"RootAnnotation"}),
Self::g_UBNFAST_2e_MappingAnnotation(node)=>serde_json::json!({"fields":{
"className":node.g_className.canonical_value(),
"paramNames":node.g_paramNames,
},"span":node.span,"type":"MappingAnnotation"}),
Self::g_UBNFAST_2e_EvalAnnotation(node)=>serde_json::json!({"fields":{
"kind":node.g_kind,
"params":node.g_params.iter().map(Ast::canonical_value).collect::<Vec<_>>(),
},"span":node.span,"type":"EvalAnnotation"}),
Self::g_UBNFAST_2e_EvalParam(node)=>serde_json::json!({"fields":{
"key":node.g_key,
"value":node.g_value,
},"span":node.span,"type":"EvalParam"}),
Self::g_UBNFAST_2e_WhitespaceAnnotation(node)=>serde_json::json!({"fields":{
"style":node.g_style,
},"span":node.span,"type":"WhitespaceAnnotation"}),
Self::g_UBNFAST_2e_LexicalContextAnnotation(node)=>serde_json::json!({"fields":{
"literals":node.g_literals,
"tokens":node.g_tokens,
},"span":node.span,"type":"LexicalContextAnnotation"}),
Self::g_UBNFAST_2e_InterleaveAnnotation(node)=>serde_json::json!({"fields":{
"profile":node.g_profile,
},"span":node.span,"type":"InterleaveAnnotation"}),
Self::g_UBNFAST_2e_BackrefAnnotation(node)=>serde_json::json!({"fields":{
"name":node.g_name,
},"span":node.span,"type":"BackrefAnnotation"}),
Self::g_UBNFAST_2e_ScopeTreeAnnotation(node)=>serde_json::json!({"fields":{
"mode":node.g_mode,
},"span":node.span,"type":"ScopeTreeAnnotation"}),
Self::g_UBNFAST_2e_DeclaresAnnotation(node)=>serde_json::json!({"fields":{
"description":node.g_description,
"symbol":node.g_symbol,
},"span":node.span,"type":"DeclaresAnnotation"}),
Self::g_UBNFAST_2e_CatalogAnnotation(node)=>serde_json::json!({"fields":{
"context":node.g_context,
},"span":node.span,"type":"CatalogAnnotation"}),
Self::g_UBNFAST_2e_LeftAssocAnnotation(node)=>serde_json::json!({"fields":{
},"span":node.span,"type":"LeftAssocAnnotation"}),
Self::g_UBNFAST_2e_RightAssocAnnotation(node)=>serde_json::json!({"fields":{
},"span":node.span,"type":"RightAssocAnnotation"}),
Self::g_UBNFAST_2e_LongestChoiceAnnotation(node)=>serde_json::json!({"fields":{
},"span":node.span,"type":"LongestChoiceAnnotation"}),
Self::g_UBNFAST_2e_UniqueLongestChoiceAnnotation(node)=>serde_json::json!({"fields":{
},"span":node.span,"type":"UniqueLongestChoiceAnnotation"}),
Self::g_UBNFAST_2e_NamePredicateAnnotation(node)=>serde_json::json!({"fields":{
"kind":node.g_kind,
"name":node.g_name,
"snapshot":node.g_snapshot,
"version":node.g_version,
},"span":node.span,"type":"NamePredicateAnnotation"}),
Self::g_UBNFAST_2e_PredicateAnnotation(node)=>serde_json::json!({"fields":{
"name":node.g_name,
},"span":node.span,"type":"PredicateAnnotation"}),
Self::g_UBNFAST_2e_PredictiveChoiceAnnotation(node)=>serde_json::json!({"fields":{
},"span":node.span,"type":"PredictiveChoiceAnnotation"}),
Self::g_UBNFAST_2e_PrecedenceAnnotation(node)=>serde_json::json!({"fields":{
"level":node.g_level,
},"span":node.span,"type":"PrecedenceAnnotation"}),
Self::g_UBNFAST_2e_DocAnnotation(node)=>serde_json::json!({"fields":{
"text":node.g_text,
},"span":node.span,"type":"DocAnnotation"}),
Self::g_UBNFAST_2e_RecoveryAnnotation(node)=>serde_json::json!({"fields":{
"mode":node.g_mode,
"syncTokens":node.g_syncTokens,
},"span":node.span,"type":"RecoveryAnnotation"}),
Self::g_UBNFAST_2e_SkipAnnotation(node)=>serde_json::json!({"fields":{
},"span":node.span,"type":"SkipAnnotation"}),
Self::g_UBNFAST_2e_CommonFieldAnnotation(node)=>serde_json::json!({"fields":{
"fieldNames":node.g_fieldNames,
},"span":node.span,"type":"CommonFieldAnnotation"}),
Self::g_UBNFAST_2e_EnumAnnotation(node)=>serde_json::json!({"fields":{
},"span":node.span,"type":"EnumAnnotation"}),
Self::g_UBNFAST_2e_SimpleAnnotation(node)=>serde_json::json!({"fields":{
"name":node.g_name,
},"span":node.span,"type":"SimpleAnnotation"}),
Self::g_UBNFAST_2e_ChoiceBody(node)=>serde_json::json!({"fields":{
"alternatives":node.g_alternatives.iter().map(Ast::canonical_value).collect::<Vec<_>>(),
},"span":node.span,"type":"ChoiceBody"}),
Self::g_UBNFAST_2e_SequenceBody(node)=>serde_json::json!({"fields":{
"elements":node.g_elements.iter().map(Ast::canonical_value).collect::<Vec<_>>(),
},"span":node.span,"type":"SequenceBody"}),
Self::g_UBNFAST_2e_AnnotatedElement(node)=>serde_json::json!({"fields":{
"bounds":node.g_bounds.as_ref().map(|v|v.canonical_value()),
"captureName":node.g_captureName,
"element":node.g_element.canonical_value(),
"postfix":node.g_postfix,
"separator":node.g_separator.as_ref().map(|v|v.canonical_value()),
"typeofConstraint":node.g_typeofConstraint.as_ref().map(|v|v.canonical_value()),
},"span":node.span,"type":"AnnotatedElement"}),
Self::g_UBNFAST_2e_BoundedQuantifier(node)=>serde_json::json!({"fields":{
"max":node.g_max,
"min":node.g_min,
"open":node.g_open,
},"span":node.span,"type":"BoundedQuantifier"}),
Self::g_UBNFAST_2e_OwnedCaptureElement(node)=>serde_json::json!({"fields":{
"body":node.g_body.canonical_value(),
"name":node.g_name,
},"span":node.span,"type":"OwnedCaptureElement"}),
Self::g_UBNFAST_2e_ReplayElement(node)=>serde_json::json!({"fields":{
"name":node.g_name,
},"span":node.span,"type":"ReplayElement"}),
Self::g_UBNFAST_2e_CaptureScopeElement(node)=>serde_json::json!({"fields":{
"body":node.g_body.canonical_value(),
},"span":node.span,"type":"CaptureScopeElement"}),
Self::g_UBNFAST_2e_CommitElement(node)=>serde_json::json!({"fields":{
"body":node.g_body.canonical_value(),
"message":node.g_message,
},"span":node.span,"type":"CommitElement"}),
Self::g_UBNFAST_2e_LabelElement(node)=>serde_json::json!({"fields":{
"body":node.g_body.canonical_value(),
"label":node.g_label,
},"span":node.span,"type":"LabelElement"}),
Self::g_UBNFAST_2e_CatchElement(node)=>serde_json::json!({"fields":{
"alternative":node.g_alternative.canonical_value(),
"body":node.g_body.canonical_value(),
"labels":node.g_labels,
},"span":node.span,"type":"CatchElement"}),
Self::g_UBNFAST_2e_GroupElement(node)=>serde_json::json!({"fields":{
"body":node.g_body.canonical_value(),
},"span":node.span,"type":"GroupElement"}),
Self::g_UBNFAST_2e_OptionalElement(node)=>serde_json::json!({"fields":{
"body":node.g_body.canonical_value(),
},"span":node.span,"type":"OptionalElement"}),
Self::g_UBNFAST_2e_RepeatElement(node)=>serde_json::json!({"fields":{
"body":node.g_body.canonical_value(),
},"span":node.span,"type":"RepeatElement"}),
Self::g_UBNFAST_2e_ErrorElement(node)=>serde_json::json!({"fields":{
"message":node.g_message,
},"span":node.span,"type":"ErrorElement"}),
Self::g_UBNFAST_2e_TerminalElement(node)=>serde_json::json!({"fields":{
"value":node.g_value,
},"span":node.span,"type":"TerminalElement"}),
Self::g_UBNFAST_2e_RuleRefElement(node)=>serde_json::json!({"fields":{
"name":node.g_name,
"namespace":node.g_namespace,
},"span":node.span,"type":"RuleRefElement"}),
Self::g_UBNFAST_2e_TypeofElement(node)=>serde_json::json!({"fields":{
"captureName":node.g_captureName,
},"span":node.span,"type":"TypeofElement"}),
Self::g_UBNFAST_2e_DottedIdentifier(node)=>serde_json::json!({"fields":{
"parts":node.g_parts,
},"span":node.span,"type":"DottedIdentifier"}),
}}
#[cfg(feature="json")] pub fn canonical_json(&self)->String {serde_json::to_string(&self.canonical_value()).expect("finite canonical AST")}
}
#[cfg(feature="json")] impl serde::Serialize for Ast {fn serialize<S:serde::Serializer>(&self,serializer:S)->Result<S::Ok,S::Error> {self.canonical_value().serialize(serializer)}}
/// D-077: arena 形の AST。所有 `Ast` はこの木から写す。
pub mod tree {
#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals, dead_code, clippy::all)]
// D-077: 採用結果の AST を arena（SoA）で持つ形。所有 `Ast` は常にこの木から写す。
//
// - 節点は `nodes: Vec<TreeNode>`（24 byte）に作った順で並ぶ。子は `slots: Vec<u32>` の添字で指す。
// - 文字列は持たない。Text 節点は入力の byte 範囲 `[a, b)` で、値は常に入力の部分文字列
//   （semantic text は trim 済み範囲か token の content 範囲で、どちらも入力の中にある）。
// - record の field は宣言順に slot を持つ: scalar / optional は 1 slot（空は `NONE`）、
//   list は 2 slot（`slots` 内の開始位置と個数。要素は record より先に `slots` へ積む）。
// - `#[doc(hidden)] pub` の構築用メソッドは生成 runtime 専用（driver が runtime を別 crate へ
//   `#[path]` で取り込むため crate 内可視にできない）。利用者は呼ばない。
// - 作ったが採用されなかった節点（値の包み直しで捨てた Text 等）も `nodes` に残る。
//   根から辿れないだけで観測には出ない（所有 `Ast` と同じ）。
use super::super::api::{NodeSpan, Span, ValueSpan};
/// 空の slot（optional の無値）と、根の無い木。
pub const NONE: u32 = u32::MAX;
pub const KIND_TEXT: u16 = 0;
pub const KIND_NULL: u16 = 1;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TreeNode {
    kind: u16,
    /// 節点を作った規則（`RULE_IDS` の添字）。Text / Null は 0。
    rule: u16,
    /// 型付き節点の作成順（`NodeSpan::node_id`）。Text / Null は 0。
    node_id: u32,
    /// code point の範囲。Text は値の出自（extent）。
    span: [u32; 2],
    /// Text: byte 範囲。record: 最初の slot。enum: variant の番号。
    a: u32,
    b: u32,
}
/// `@nestedCaptures` の値の境界 1 つ（#172）。record の nested field の slot はこの添字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NestedCell {
    /// `CELL_VALUE` / `CELL_OPTIONAL` / `CELL_LIST`。
    kind: u8,
    /// 値の葉が i32 なら `a` が値（`CELL_VALUE` のとき）。
    integer: bool,
    /// 値の葉が mapped node / enum なら `a` が木の節点（`CELL_VALUE` のとき、#173）。
    node: bool,
    /// code point の範囲。
    span: [u32; 2],
    /// 原文の byte 範囲。
    bytes: [u32; 2],
    /// optional: 子の cell（無ければ `NONE`）。list: `cell_items` の開始。value(i32): 値。
    a: u32,
    /// list: 要素の数。
    b: u32,
}
pub const CELL_VALUE: u8 = 0;
pub const CELL_OPTIONAL: u8 = 1;
pub const CELL_LIST: u8 = 2;
/// value の境界の葉の種類（#173）。text・i32・mapped node / enum。
pub const LEAF_TEXT: u8 = 0;
pub const LEAF_INTEGER: u8 = 1;
pub const LEAF_NODE: u8 = 2;
/// 1 回の parse の AST を arena に持つ木（`ParseOptions::ast_tree`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AstTree {
    source: String,
    nodes: Vec<TreeNode>,
    slots: Vec<u32>,
    cells: Vec<NestedCell>,
    cell_items: Vec<u32>,
    typed: u32,
    root: u32,
}
impl Default for AstTree {
    fn default() -> Self {
        Self {
            source: String::new(),
            nodes: Vec::new(),
            slots: Vec::new(),
            cells: Vec::new(),
            cell_items: Vec::new(),
            typed: 0,
            root: NONE,
        }
    }
}
fn to_u32(value: usize) -> u32 {
    u32::try_from(value).expect("AST tree offsets fit in u32 (input_bytes <= u32::MAX)")
}
fn span_of(node: &TreeNode) -> Span {
    [node.span[0] as usize, node.span[1] as usize]
}
impl AstTree {
    /// 解析した入力（Text 節点の値はこの部分文字列）。
    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn root(&self) -> Option<NodeRef<'_>> {
        (self.root != NONE).then_some(NodeRef {
            tree: self,
            id: self.root,
        })
    }
    /// 任意の節点（`NodeRef::id` の値）。範囲外は `None`。
    pub fn node(&self, id: u32) -> Option<NodeRef<'_>> {
        ((id as usize) < self.nodes.len()).then_some(NodeRef { tree: self, id })
    }
    /// arena の節点数（Text と、根から辿れない節点を含む）。
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
    /// 子の参照に使っている slot（u32）の数。
    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }
    /// 型付き節点の数（`Statistics::ast_nodes` と同じ）。
    pub fn typed_node_count(&self) -> usize {
        self.typed as usize
    }
    /// 所有 `Ast` へ写す（`ParseOptions::build_ast` が作るものと同じ値）。
    pub fn to_ast(&self) -> Option<super::Ast> {
        self.root().map(|root| root.to_ast())
    }
    /// `ParseResult::node_spans` と同じ表（作成順）。
    pub fn node_spans(&self) -> Vec<NodeSpan> {
        let mut out = Vec::with_capacity(self.typed as usize);
        self.push_node_spans(&mut out);
        out
    }
    /// `ParseOptions::value_spans` と同じ表（canonical AST の JSON pointer 順）。
    pub fn value_spans(&self) -> Vec<ValueSpan> {
        let mut out = Vec::new();
        if self.root != NONE {
            let mut path = String::with_capacity(128);
            self.collect_value_spans(&self.source, self.root, &mut path, &mut out);
        }
        out
    }
    /// この木が確保している byte 数（容量ベース）。
    pub fn heap_bytes(&self) -> usize {
        self.source.capacity()
            + self.nodes.capacity() * std::mem::size_of::<TreeNode>()
            + self.slots.capacity() * std::mem::size_of::<u32>()
            + self.cells.capacity() * std::mem::size_of::<NestedCell>()
            + self.cell_items.capacity() * std::mem::size_of::<u32>()
    }
    #[doc(hidden)]
    pub fn push_node_spans(&self, out: &mut Vec<NodeSpan>) {
        for node in &self.nodes {
            if node.kind > KIND_NULL {
                out.push(NodeSpan {
                    node_id: node.node_id as usize,
                    rule_id: RULE_IDS[node.rule as usize],
                    node_type: TYPE_NAMES[node.kind as usize],
                    span: span_of(node),
                });
            }
        }
    }
    #[doc(hidden)]
    pub fn clear(&mut self) {
        self.source.clear();
        self.nodes.clear();
        self.slots.clear();
        self.cells.clear();
        self.cell_items.clear();
        self.typed = 0;
        self.root = NONE;
    }
    #[doc(hidden)]
    pub fn reserve(&mut self, nodes: usize, slots: usize) {
        self.nodes.reserve(nodes);
        self.slots.reserve(slots);
    }
    #[doc(hidden)]
    pub fn set_root(&mut self, root: u32) {
        self.root = root;
    }
    #[doc(hidden)]
    pub fn set_source(&mut self, source: &str) {
        self.source.clear();
        self.source.push_str(source);
    }
    #[inline]
    fn push(&mut self, node: TreeNode) -> u32 {
        let id = to_u32(self.nodes.len());
        self.nodes.push(node);
        id
    }
    /// 入力 `[bytes[0], bytes[1])` を値とする Text 節点。`extent` は値の出自（code point）。
    #[inline]
    #[doc(hidden)]
    pub fn text(&mut self, extent: Span, bytes: [usize; 2]) -> u32 {
        self.push(TreeNode {
            kind: KIND_TEXT,
            rule: 0,
            node_id: 0,
            span: [to_u32(extent[0]), to_u32(extent[1])],
            a: to_u32(bytes[0]),
            b: to_u32(bytes[1]),
        })
    }
    /// Text の出自を付け直す（leaf 型へ昇格した Text は capture の範囲を出自にする）。
    #[doc(hidden)]
    pub fn set_extent(&mut self, id: u32, extent: Span) {
        self.nodes[id as usize].span = [to_u32(extent[0]), to_u32(extent[1])];
    }
    /// list field の要素を積み、record の 2 slot（開始, 個数）を返す。
    #[inline]
    #[doc(hidden)]
    pub fn list(&mut self, items: &[u32]) -> [u32; 2] {
        let start = to_u32(self.slots.len());
        self.slots.extend_from_slice(items);
        [start, to_u32(items.len())]
    }
    /// nested の境界 1 つを積み、その添字を返す（#172）。`items` は list の要素の cell。
    #[doc(hidden)]
    pub fn nested_cell(&mut self, kind: u8, span: Span, bytes: [usize; 2], child: Option<u32>, items: &[u32], integer: Option<i32>) -> u32 {
        let (a, b) = match kind {
            CELL_OPTIONAL => (child.unwrap_or(NONE), 0),
            CELL_LIST => {
                let start = to_u32(self.cell_items.len());
                self.cell_items.extend_from_slice(items);
                (start, to_u32(items.len()))
            }
            _ => (integer.map_or(0, |v| v as u32), 0),
        };
        let id = to_u32(self.cells.len());
        self.cells.push(NestedCell {
            kind,
            integer: integer.is_some(),
            node: false,
            span: [to_u32(span[0]), to_u32(span[1])],
            bytes: [to_u32(bytes[0]), to_u32(bytes[1])],
            a,
            b,
        });
        id
    }
    /// 葉が mapped node / enum の value の境界（#173）。`node` は木の節点。
    #[doc(hidden)]
    pub fn nested_node_cell(&mut self, span: Span, bytes: [usize; 2], node: u32) -> u32 {
        let id = to_u32(self.cells.len());
        self.cells.push(NestedCell {
            kind: CELL_VALUE,
            integer: false,
            node: true,
            span: [to_u32(span[0]), to_u32(span[1])],
            bytes: [to_u32(bytes[0]), to_u32(bytes[1])],
            a: node,
            b: 0,
        });
        id
    }
    #[doc(hidden)]
    pub fn nested_value_spans(&self, source: &str, cell: u32, path: &mut String, out: &mut Vec<ValueSpan>) {
        let c = self.cells[cell as usize];
        if c.kind == CELL_VALUE && c.node {
            self.collect_value_spans(source, c.a, path, out);
            return;
        }
        match c.kind {
            CELL_OPTIONAL => {
                if c.a != NONE {
                    self.nested_value_spans(source, c.a, path, out);
                }
            }
            CELL_LIST => {
                for i in 0..c.b {
                    let item = self.cell_items[(c.a + i) as usize];
                    let len = path.len();
                    let _ = std::fmt::Write::write_fmt(path, format_args!("/{i}"));
                    self.nested_value_spans(source, item, path, out);
                    path.truncate(len);
                }
            }
            _ => out.push(ValueSpan {
                path: path.clone(),
                span: [c.span[0] as usize, c.span[1] as usize],
                text: Some(source[c.bytes[0] as usize..c.bytes[1] as usize].to_owned()),
            }),
        }
    }
    /// nested の境界（record の nested field の値）。
    pub fn nested(&self, cell: u32) -> NestedRef<'_> {
        NestedRef { tree: self, cell }
    }
    #[inline]
    #[doc(hidden)]
    pub fn record(&mut self, kind: u16, rule: u16, span: Span, fields: &[u32]) -> u32 {
        let first = to_u32(self.slots.len());
        self.slots.extend_from_slice(fields);
        let node_id = self.typed;
        self.typed += 1;
        self.push(TreeNode {
            kind,
            rule,
            node_id,
            span: [to_u32(span[0]), to_u32(span[1])],
            a: first,
            b: to_u32(fields.len()),
        })
    }
    #[inline]
    #[doc(hidden)]
    pub fn enumeration(&mut self, kind: u16, rule: u16, span: Span, value: u32) -> u32 {
        let node_id = self.typed;
        self.typed += 1;
        self.push(TreeNode {
            kind,
            rule,
            node_id,
            span: [to_u32(span[0]), to_u32(span[1])],
            a: value,
            b: 0,
        })
    }
    #[inline]
    #[doc(hidden)]
    pub fn kind(&self, id: u32) -> u16 {
        self.nodes[id as usize].kind
    }
    #[doc(hidden)]
    pub fn type_id_of(&self, id: u32) -> &'static str {
        TYPE_IDS[self.kind(id) as usize]
    }
    #[doc(hidden)]
    pub fn type_name_of(&self, id: u32) -> &'static str {
        TYPE_NAMES[self.kind(id) as usize]
    }
    #[inline]
    fn slot(&self, id: u32, index: usize) -> u32 {
        self.slots[self.nodes[id as usize].a as usize + index]
    }
    #[inline]
    fn items(&self, id: u32, index: usize) -> &[u32] {
        let first = self.nodes[id as usize].a as usize + index;
        let (start, len) = (self.slots[first] as usize, self.slots[first + 1] as usize);
        &self.slots[start..start + len]
    }
    /// list field の要素（`slots` の開始位置と個数）。
    #[inline]
    fn list_at(&self, start: u32, len: u32) -> &[u32] {
        &self.slots[start as usize..start as usize + len as usize]
    }
    #[inline]
    fn text_in<'s>(&self, source: &'s str, id: u32) -> &'s str {
        let node = &self.nodes[id as usize];
        &source[node.a as usize..node.b as usize]
    }
    fn text_value_span(&self, source: &str, id: u32, path: &str, out: &mut Vec<ValueSpan>) {
        out.push(ValueSpan {
            path: path.to_owned(),
            span: span_of(&self.nodes[id as usize]),
            text: Some(self.text_in(source, id).to_owned()),
        });
    }
}
/// `@nestedCaptures` の値の境界（#172）。optional / list の container と text / i32 の葉。
/// 境界の種類・原文の code point 範囲・原文を持ち、所有 `Ast` の型付き値もここから写す。
#[derive(Clone, Copy)]
pub struct NestedRef<'t> {
    tree: &'t AstTree,
    cell: u32,
}
impl std::fmt::Debug for NestedRef<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NestedRef").field("kind", &self.kind()).field("span", &self.span()).finish()
    }
}
impl<'t> NestedRef<'t> {
    fn cell(&self) -> &'t NestedCell {
        &self.tree.cells[self.cell as usize]
    }
    /// `value` / `optional` / `list`（Classic の境界の種類）。
    pub fn kind(&self) -> &'static str {
        match self.cell().kind {
            CELL_OPTIONAL => "optional",
            CELL_LIST => "list",
            _ => "value",
        }
    }
    /// 原文の code point 範囲。
    pub fn span(&self) -> Span {
        let c = self.cell();
        [c.span[0] as usize, c.span[1] as usize]
    }
    /// 原文（正規化・trim なし）。
    pub fn text(&self) -> &'t str {
        let c = self.cell();
        &self.tree.source_or_empty()[c.bytes[0] as usize..c.bytes[1] as usize]
    }
    /// optional の中身（無ければ `None`）。
    pub fn some(&self) -> Option<Self> {
        let c = self.cell();
        (c.kind == CELL_OPTIONAL && c.a != NONE).then_some(Self { tree: self.tree, cell: c.a })
    }
    /// list の要素（出現順）。optional なら中身 0〜1 個。
    pub fn children(&self) -> Vec<Self> {
        let c = self.cell();
        match c.kind {
            CELL_LIST => self.tree.cell_items[c.a as usize..(c.a + c.b) as usize]
                .iter()
                .map(|&cell| Self { tree: self.tree, cell })
                .collect(),
            CELL_OPTIONAL => self.some().into_iter().collect(),
            _ => Vec::new(),
        }
    }
    /// i32 の葉の値。
    pub fn integer(&self) -> Option<i32> {
        let c = self.cell();
        (c.kind == CELL_VALUE && c.integer).then_some(c.a as i32)
    }
    /// mapped node / enum の葉の節点（#173）。
    pub fn node(&self) -> Option<NodeRef<'t>> {
        let c = self.cell();
        (c.kind == CELL_VALUE && c.node).then_some(NodeRef { tree: self.tree, id: c.a })
    }
}
impl AstTree {
    fn source_or_empty(&self) -> &str {
        &self.source
    }
    #[doc(hidden)]
    pub fn nested_text<'s>(&self, source: &'s str, cell: u32) -> &'s str {
        let c = &self.cells[cell as usize];
        &source[c.bytes[0] as usize..c.bytes[1] as usize]
    }
    /// value の境界の葉の種類（`LEAF_TEXT` / `LEAF_INTEGER` / `LEAF_NODE`、#173）。
    #[doc(hidden)]
    pub fn nested_leaf(&self, cell: u32) -> u8 {
        let c = self.cells[cell as usize];
        if c.node {
            LEAF_NODE
        } else if c.integer {
            LEAF_INTEGER
        } else {
            LEAF_TEXT
        }
    }
    #[doc(hidden)]
    pub fn nested_node(&self, cell: u32) -> u32 {
        self.cells[cell as usize].a
    }
    #[doc(hidden)]
    pub fn nested_integer(&self, cell: u32) -> i32 {
        self.cells[cell as usize].a as i32
    }
    #[doc(hidden)]
    pub fn nested_some(&self, cell: u32) -> Option<u32> {
        let c = &self.cells[cell as usize];
        (c.a != NONE).then_some(c.a)
    }
    #[doc(hidden)]
    pub fn nested_items(&self, cell: u32) -> &[u32] {
        let c = &self.cells[cell as usize];
        &self.cell_items[c.a as usize..(c.a + c.b) as usize]
    }
    #[doc(hidden)]
    pub fn nested_span(&self, cell: u32) -> Span {
        let c = &self.cells[cell as usize];
        [c.span[0] as usize, c.span[1] as usize]
    }
    #[doc(hidden)]
    pub fn nested_kind(&self, cell: u32) -> u8 {
        self.cells[cell as usize].kind
    }
}
/// 木の 1 節点（Text / Null / 型付き節点）。
#[derive(Clone, Copy)]
pub struct NodeRef<'t> {
    tree: &'t AstTree,
    id: u32,
}
impl PartialEq for NodeRef<'_> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.tree, other.tree) && self.id == other.id
    }
}
impl Eq for NodeRef<'_> {}
impl std::fmt::Debug for NodeRef<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NodeRef")
            .field("id", &self.id)
            .field("type", &self.type_name())
            .finish()
    }
}
impl<'t> NodeRef<'t> {
    pub fn id(&self) -> u32 {
        self.id
    }
    pub fn tree(&self) -> &'t AstTree {
        self.tree
    }
    /// 型付き節点の範囲（code point）。Text / Null は `None`（`Ast::span` と同じ）。
    pub fn span(&self) -> Option<Span> {
        let node = &self.tree.nodes[self.id as usize];
        (node.kind > KIND_NULL).then(|| span_of(node))
    }
    pub fn type_name(&self) -> &'static str {
        self.tree.type_name_of(self.id)
    }
    pub fn type_id(&self) -> &'static str {
        self.tree.type_id_of(self.id)
    }
    /// Text 節点の値（入力の部分文字列、複製しない）。
    pub fn text(&self) -> Option<&'t str> {
        (self.tree.kind(self.id) == KIND_TEXT)
            .then(|| self.tree.text_in(&self.tree.source, self.id))
    }
    pub fn is_null(&self) -> bool {
        self.tree.kind(self.id) == KIND_NULL
    }
    pub fn to_ast(&self) -> super::Ast {
        self.tree.project(&self.tree.source, self.id)
    }
}
/// list field（要素は節点）。
#[derive(Clone, Copy)]
pub struct NodeList<'t> {
    tree: &'t AstTree,
    ids: &'t [u32],
}
impl std::fmt::Debug for NodeList<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}
impl<'t> NodeList<'t> {
    pub fn len(&self) -> usize {
        self.ids.len()
    }
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }
    pub fn get(&self, index: usize) -> Option<NodeRef<'t>> {
        let tree = self.tree;
        self.ids.get(index).map(|&id| NodeRef { tree, id })
    }
    pub fn iter(&self) -> impl ExactSizeIterator<Item = NodeRef<'t>> + 't {
        let tree = self.tree;
        self.ids.iter().map(move |&id| NodeRef { tree, id })
    }
}
/// list field（要素は文字列。入力の部分文字列を返す）。
#[derive(Clone, Copy)]
pub struct TextList<'t> {
    tree: &'t AstTree,
    ids: &'t [u32],
}
impl std::fmt::Debug for TextList<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}
impl<'t> TextList<'t> {
    pub fn len(&self) -> usize {
        self.ids.len()
    }
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }
    pub fn get(&self, index: usize) -> Option<&'t str> {
        let tree = self.tree;
        self.ids
            .get(index)
            .map(|&id| tree.text_in(&tree.source, id))
    }
    pub fn iter(&self) -> impl ExactSizeIterator<Item = &'t str> + 't {
        let tree = self.tree;
        self.ids
            .iter()
            .map(move |&id| tree.text_in(&tree.source, id))
    }
}
pub const K_g_UBNFAST_2e_UBNFFile: u16 = 2;
pub const K_g_UBNFAST_2e_ImportDecl: u16 = 3;
pub const K_g_UBNFAST_2e_GrammarDecl: u16 = 4;
pub const K_g_UBNFAST_2e_GlobalSetting: u16 = 5;
pub const K_g_UBNFAST_2e_StringSettingValue: u16 = 6;
pub const K_g_UBNFAST_2e_BlockSettingValue: u16 = 7;
pub const K_g_UBNFAST_2e_KeyValuePair: u16 = 8;
pub const K_g_UBNFAST_2e_TokenDecl: u16 = 9;
pub const K_g_UBNFAST_2e_DeclarativeTokenValue: u16 = 10;
pub const K_g_UBNFAST_2e_LexicalChoice: u16 = 11;
pub const K_g_UBNFAST_2e_LexicalSequence: u16 = 12;
pub const K_g_UBNFAST_2e_LexicalElement: u16 = 13;
pub const K_g_UBNFAST_2e_LexicalLiteral: u16 = 14;
pub const K_g_UBNFAST_2e_LexicalGroup: u16 = 15;
pub const K_g_UBNFAST_2e_LexicalOptional: u16 = 16;
pub const K_g_UBNFAST_2e_LexicalRepeat: u16 = 17;
pub const K_g_UBNFAST_2e_LexicalLookahead: u16 = 18;
pub const K_g_UBNFAST_2e_LexicalNegativeLookahead: u16 = 19;
pub const K_g_UBNFAST_2e_LexicalCapture: u16 = 20;
pub const K_g_UBNFAST_2e_LexicalSameAs: u16 = 21;
pub const K_g_UBNFAST_2e_LexicalRange: u16 = 22;
pub const K_g_UBNFAST_2e_LexicalNegation: u16 = 23;
pub const K_g_UBNFAST_2e_LexicalXidIdentifier: u16 = 24;
pub const K_g_UBNFAST_2e_LexicalReference: u16 = 25;
pub const K_g_UBNFAST_2e_UntilExpression: u16 = 26;
pub const K_g_UBNFAST_2e_NegationExpression: u16 = 27;
pub const K_g_UBNFAST_2e_LookaheadExpression: u16 = 28;
pub const K_g_UBNFAST_2e_NegativeLookaheadExpression: u16 = 29;
pub const K_g_UBNFAST_2e_CharRangeExpression: u16 = 30;
pub const K_g_UBNFAST_2e_CIExpression: u16 = 31;
pub const K_g_UBNFAST_2e_AdapterExpression: u16 = 32;
pub const K_g_UBNFAST_2e_AnyExpression: u16 = 33;
pub const K_g_UBNFAST_2e_EofExpression: u16 = 34;
pub const K_g_UBNFAST_2e_EmptyExpression: u16 = 35;
pub const K_g_UBNFAST_2e_RuleDecl: u16 = 36;
pub const K_g_UBNFAST_2e_RootAnnotation: u16 = 37;
pub const K_g_UBNFAST_2e_MappingAnnotation: u16 = 38;
pub const K_g_UBNFAST_2e_EvalAnnotation: u16 = 39;
pub const K_g_UBNFAST_2e_EvalParam: u16 = 40;
pub const K_g_UBNFAST_2e_WhitespaceAnnotation: u16 = 41;
pub const K_g_UBNFAST_2e_LexicalContextAnnotation: u16 = 42;
pub const K_g_UBNFAST_2e_InterleaveAnnotation: u16 = 43;
pub const K_g_UBNFAST_2e_BackrefAnnotation: u16 = 44;
pub const K_g_UBNFAST_2e_ScopeTreeAnnotation: u16 = 45;
pub const K_g_UBNFAST_2e_DeclaresAnnotation: u16 = 46;
pub const K_g_UBNFAST_2e_CatalogAnnotation: u16 = 47;
pub const K_g_UBNFAST_2e_LeftAssocAnnotation: u16 = 48;
pub const K_g_UBNFAST_2e_RightAssocAnnotation: u16 = 49;
pub const K_g_UBNFAST_2e_LongestChoiceAnnotation: u16 = 50;
pub const K_g_UBNFAST_2e_UniqueLongestChoiceAnnotation: u16 = 51;
pub const K_g_UBNFAST_2e_NamePredicateAnnotation: u16 = 52;
pub const K_g_UBNFAST_2e_PredicateAnnotation: u16 = 53;
pub const K_g_UBNFAST_2e_PredictiveChoiceAnnotation: u16 = 54;
pub const K_g_UBNFAST_2e_PrecedenceAnnotation: u16 = 55;
pub const K_g_UBNFAST_2e_DocAnnotation: u16 = 56;
pub const K_g_UBNFAST_2e_RecoveryAnnotation: u16 = 57;
pub const K_g_UBNFAST_2e_SkipAnnotation: u16 = 58;
pub const K_g_UBNFAST_2e_CommonFieldAnnotation: u16 = 59;
pub const K_g_UBNFAST_2e_EnumAnnotation: u16 = 60;
pub const K_g_UBNFAST_2e_SimpleAnnotation: u16 = 61;
pub const K_g_UBNFAST_2e_ChoiceBody: u16 = 62;
pub const K_g_UBNFAST_2e_SequenceBody: u16 = 63;
pub const K_g_UBNFAST_2e_AnnotatedElement: u16 = 64;
pub const K_g_UBNFAST_2e_BoundedQuantifier: u16 = 65;
pub const K_g_UBNFAST_2e_OwnedCaptureElement: u16 = 66;
pub const K_g_UBNFAST_2e_ReplayElement: u16 = 67;
pub const K_g_UBNFAST_2e_CaptureScopeElement: u16 = 68;
pub const K_g_UBNFAST_2e_CommitElement: u16 = 69;
pub const K_g_UBNFAST_2e_LabelElement: u16 = 70;
pub const K_g_UBNFAST_2e_CatchElement: u16 = 71;
pub const K_g_UBNFAST_2e_GroupElement: u16 = 72;
pub const K_g_UBNFAST_2e_OptionalElement: u16 = 73;
pub const K_g_UBNFAST_2e_RepeatElement: u16 = 74;
pub const K_g_UBNFAST_2e_ErrorElement: u16 = 75;
pub const K_g_UBNFAST_2e_TerminalElement: u16 = 76;
pub const K_g_UBNFAST_2e_RuleRefElement: u16 = 77;
pub const K_g_UBNFAST_2e_TypeofElement: u16 = 78;
pub const K_g_UBNFAST_2e_DottedIdentifier: u16 = 79;
pub(crate) const TYPE_IDS: &[&str] = &["text","null","UBNFAST.UBNFFile","UBNFAST.ImportDecl","UBNFAST.GrammarDecl","UBNFAST.GlobalSetting","UBNFAST.StringSettingValue","UBNFAST.BlockSettingValue","UBNFAST.KeyValuePair","UBNFAST.TokenDecl","UBNFAST.DeclarativeTokenValue","UBNFAST.LexicalChoice","UBNFAST.LexicalSequence","UBNFAST.LexicalElement","UBNFAST.LexicalLiteral","UBNFAST.LexicalGroup","UBNFAST.LexicalOptional","UBNFAST.LexicalRepeat","UBNFAST.LexicalLookahead","UBNFAST.LexicalNegativeLookahead","UBNFAST.LexicalCapture","UBNFAST.LexicalSameAs","UBNFAST.LexicalRange","UBNFAST.LexicalNegation","UBNFAST.LexicalXidIdentifier","UBNFAST.LexicalReference","UBNFAST.UntilExpression","UBNFAST.NegationExpression","UBNFAST.LookaheadExpression","UBNFAST.NegativeLookaheadExpression","UBNFAST.CharRangeExpression","UBNFAST.CIExpression","UBNFAST.AdapterExpression","UBNFAST.AnyExpression","UBNFAST.EofExpression","UBNFAST.EmptyExpression","UBNFAST.RuleDecl","UBNFAST.RootAnnotation","UBNFAST.MappingAnnotation","UBNFAST.EvalAnnotation","UBNFAST.EvalParam","UBNFAST.WhitespaceAnnotation","UBNFAST.LexicalContextAnnotation","UBNFAST.InterleaveAnnotation","UBNFAST.BackrefAnnotation","UBNFAST.ScopeTreeAnnotation","UBNFAST.DeclaresAnnotation","UBNFAST.CatalogAnnotation","UBNFAST.LeftAssocAnnotation","UBNFAST.RightAssocAnnotation","UBNFAST.LongestChoiceAnnotation","UBNFAST.UniqueLongestChoiceAnnotation","UBNFAST.NamePredicateAnnotation","UBNFAST.PredicateAnnotation","UBNFAST.PredictiveChoiceAnnotation","UBNFAST.PrecedenceAnnotation","UBNFAST.DocAnnotation","UBNFAST.RecoveryAnnotation","UBNFAST.SkipAnnotation","UBNFAST.CommonFieldAnnotation","UBNFAST.EnumAnnotation","UBNFAST.SimpleAnnotation","UBNFAST.ChoiceBody","UBNFAST.SequenceBody","UBNFAST.AnnotatedElement","UBNFAST.BoundedQuantifier","UBNFAST.OwnedCaptureElement","UBNFAST.ReplayElement","UBNFAST.CaptureScopeElement","UBNFAST.CommitElement","UBNFAST.LabelElement","UBNFAST.CatchElement","UBNFAST.GroupElement","UBNFAST.OptionalElement","UBNFAST.RepeatElement","UBNFAST.ErrorElement","UBNFAST.TerminalElement","UBNFAST.RuleRefElement","UBNFAST.TypeofElement","UBNFAST.DottedIdentifier"];
pub(crate) const TYPE_NAMES: &[&str] = &["text","null","UBNFFile","ImportDecl","GrammarDecl","GlobalSetting","StringSettingValue","BlockSettingValue","KeyValuePair","TokenDecl","DeclarativeTokenValue","LexicalChoice","LexicalSequence","LexicalElement","LexicalLiteral","LexicalGroup","LexicalOptional","LexicalRepeat","LexicalLookahead","LexicalNegativeLookahead","LexicalCapture","LexicalSameAs","LexicalRange","LexicalNegation","LexicalXidIdentifier","LexicalReference","UntilExpression","NegationExpression","LookaheadExpression","NegativeLookaheadExpression","CharRangeExpression","CIExpression","AdapterExpression","AnyExpression","EofExpression","EmptyExpression","RuleDecl","RootAnnotation","MappingAnnotation","EvalAnnotation","EvalParam","WhitespaceAnnotation","LexicalContextAnnotation","InterleaveAnnotation","BackrefAnnotation","ScopeTreeAnnotation","DeclaresAnnotation","CatalogAnnotation","LeftAssocAnnotation","RightAssocAnnotation","LongestChoiceAnnotation","UniqueLongestChoiceAnnotation","NamePredicateAnnotation","PredicateAnnotation","PredictiveChoiceAnnotation","PrecedenceAnnotation","DocAnnotation","RecoveryAnnotation","SkipAnnotation","CommonFieldAnnotation","EnumAnnotation","SimpleAnnotation","ChoiceBody","SequenceBody","AnnotatedElement","BoundedQuantifier","OwnedCaptureElement","ReplayElement","CaptureScopeElement","CommitElement","LabelElement","CatchElement","GroupElement","OptionalElement","RepeatElement","ErrorElement","TerminalElement","RuleRefElement","TypeofElement","DottedIdentifier"];
pub(crate) const RULE_IDS: &[&str] = &["UBNF::UBNFFile", "UBNF::ImportDecl", "UBNF::GrammarDecl", "UBNF::GlobalSetting", "UBNF::SettingValue", "UBNF::StringSettingValue", "UBNF::BlockSettingValue", "UBNF::KeyValuePair", "UBNF::TokenDecl", "UBNF::DeclarativeTokenValue", "UBNF::LexicalBody", "UBNF::LexicalSequence", "UBNF::LexicalElement", "UBNF::LexicalAtom", "UBNF::LexicalLiteral", "UBNF::LexicalGroup", "UBNF::LexicalOptional", "UBNF::LexicalRepeat", "UBNF::LexicalLookahead", "UBNF::LexicalNegativeLookahead", "UBNF::LexicalCapture", "UBNF::LexicalSameAs", "UBNF::LexicalRange", "UBNF::LexicalNegation", "UBNF::LexicalXidIdentifier", "UBNF::LexicalReference", "UBNF::TokenValue", "UBNF::UntilExpression", "UBNF::NegationExpression", "UBNF::LookaheadExpression", "UBNF::NegativeLookaheadExpression", "UBNF::CharRangeExpression", "UBNF::CIExpression", "UBNF::AdapterExpression", "UBNF::AnyExpression", "UBNF::EofExpression", "UBNF::EmptyExpression", "UBNF::RuleDecl", "UBNF::Annotation", "UBNF::RootAnnotation", "UBNF::MappingAnnotation", "UBNF::EvalAnnotation", "UBNF::EvalParam", "UBNF::WhitespaceAnnotation", "UBNF::LexicalContextAnnotation", "UBNF::InterleaveAnnotation", "UBNF::BackrefAnnotation", "UBNF::ScopeTreeAnnotation", "UBNF::DeclaresAnnotation", "UBNF::CatalogAnnotation", "UBNF::LeftAssocAnnotation", "UBNF::RightAssocAnnotation", "UBNF::LongestChoiceAnnotation", "UBNF::UniqueLongestChoiceAnnotation", "UBNF::NamePredicateAnnotation", "UBNF::PredicateAnnotation", "UBNF::PredictiveChoiceAnnotation", "UBNF::PrecedenceAnnotation", "UBNF::DocAnnotation", "UBNF::RecoveryAnnotation", "UBNF::SkipAnnotation", "UBNF::CommonFieldAnnotation", "UBNF::EnumAnnotation", "UBNF::SimpleAnnotation", "UBNF::ChoiceBody", "UBNF::SequenceBody", "UBNF::AnnotatedElement", "UBNF::PostfixQuantifier", "UBNF::BoundedQuantifier", "UBNF::AtomicElement", "UBNF::OwnedCaptureElement", "UBNF::ReplayElement", "UBNF::CaptureScopeElement", "UBNF::CommitElement", "UBNF::LabelElement", "UBNF::CatchElement", "UBNF::GroupElement", "UBNF::OptionalElement", "UBNF::RepeatElement", "UBNF::ErrorElement", "UBNF::TerminalElement", "UBNF::QuantifiedRef", "UBNF::TypeofElement", "UBNF::DottedIdentifier", "UBNF::RuleBody"];
/// `super::Ast` と同じ形の、木への参照。
#[derive(Clone, Copy, Debug)]
pub enum Node<'t> { Text(&'t str), Null,
g_UBNFAST_2e_UBNFFile(g_UBNFAST_2e_UBNFFile<'t>),
g_UBNFAST_2e_ImportDecl(g_UBNFAST_2e_ImportDecl<'t>),
g_UBNFAST_2e_GrammarDecl(g_UBNFAST_2e_GrammarDecl<'t>),
g_UBNFAST_2e_GlobalSetting(g_UBNFAST_2e_GlobalSetting<'t>),
g_UBNFAST_2e_StringSettingValue(g_UBNFAST_2e_StringSettingValue<'t>),
g_UBNFAST_2e_BlockSettingValue(g_UBNFAST_2e_BlockSettingValue<'t>),
g_UBNFAST_2e_KeyValuePair(g_UBNFAST_2e_KeyValuePair<'t>),
g_UBNFAST_2e_TokenDecl(g_UBNFAST_2e_TokenDecl<'t>),
g_UBNFAST_2e_DeclarativeTokenValue(g_UBNFAST_2e_DeclarativeTokenValue<'t>),
g_UBNFAST_2e_LexicalChoice(g_UBNFAST_2e_LexicalChoice<'t>),
g_UBNFAST_2e_LexicalSequence(g_UBNFAST_2e_LexicalSequence<'t>),
g_UBNFAST_2e_LexicalElement(g_UBNFAST_2e_LexicalElement<'t>),
g_UBNFAST_2e_LexicalLiteral(g_UBNFAST_2e_LexicalLiteral<'t>),
g_UBNFAST_2e_LexicalGroup(g_UBNFAST_2e_LexicalGroup<'t>),
g_UBNFAST_2e_LexicalOptional(g_UBNFAST_2e_LexicalOptional<'t>),
g_UBNFAST_2e_LexicalRepeat(g_UBNFAST_2e_LexicalRepeat<'t>),
g_UBNFAST_2e_LexicalLookahead(g_UBNFAST_2e_LexicalLookahead<'t>),
g_UBNFAST_2e_LexicalNegativeLookahead(g_UBNFAST_2e_LexicalNegativeLookahead<'t>),
g_UBNFAST_2e_LexicalCapture(g_UBNFAST_2e_LexicalCapture<'t>),
g_UBNFAST_2e_LexicalSameAs(g_UBNFAST_2e_LexicalSameAs<'t>),
g_UBNFAST_2e_LexicalRange(g_UBNFAST_2e_LexicalRange<'t>),
g_UBNFAST_2e_LexicalNegation(g_UBNFAST_2e_LexicalNegation<'t>),
g_UBNFAST_2e_LexicalXidIdentifier(g_UBNFAST_2e_LexicalXidIdentifier<'t>),
g_UBNFAST_2e_LexicalReference(g_UBNFAST_2e_LexicalReference<'t>),
g_UBNFAST_2e_UntilExpression(g_UBNFAST_2e_UntilExpression<'t>),
g_UBNFAST_2e_NegationExpression(g_UBNFAST_2e_NegationExpression<'t>),
g_UBNFAST_2e_LookaheadExpression(g_UBNFAST_2e_LookaheadExpression<'t>),
g_UBNFAST_2e_NegativeLookaheadExpression(g_UBNFAST_2e_NegativeLookaheadExpression<'t>),
g_UBNFAST_2e_CharRangeExpression(g_UBNFAST_2e_CharRangeExpression<'t>),
g_UBNFAST_2e_CIExpression(g_UBNFAST_2e_CIExpression<'t>),
g_UBNFAST_2e_AdapterExpression(g_UBNFAST_2e_AdapterExpression<'t>),
g_UBNFAST_2e_AnyExpression(g_UBNFAST_2e_AnyExpression<'t>),
g_UBNFAST_2e_EofExpression(g_UBNFAST_2e_EofExpression<'t>),
g_UBNFAST_2e_EmptyExpression(g_UBNFAST_2e_EmptyExpression<'t>),
g_UBNFAST_2e_RuleDecl(g_UBNFAST_2e_RuleDecl<'t>),
g_UBNFAST_2e_RootAnnotation(g_UBNFAST_2e_RootAnnotation<'t>),
g_UBNFAST_2e_MappingAnnotation(g_UBNFAST_2e_MappingAnnotation<'t>),
g_UBNFAST_2e_EvalAnnotation(g_UBNFAST_2e_EvalAnnotation<'t>),
g_UBNFAST_2e_EvalParam(g_UBNFAST_2e_EvalParam<'t>),
g_UBNFAST_2e_WhitespaceAnnotation(g_UBNFAST_2e_WhitespaceAnnotation<'t>),
g_UBNFAST_2e_LexicalContextAnnotation(g_UBNFAST_2e_LexicalContextAnnotation<'t>),
g_UBNFAST_2e_InterleaveAnnotation(g_UBNFAST_2e_InterleaveAnnotation<'t>),
g_UBNFAST_2e_BackrefAnnotation(g_UBNFAST_2e_BackrefAnnotation<'t>),
g_UBNFAST_2e_ScopeTreeAnnotation(g_UBNFAST_2e_ScopeTreeAnnotation<'t>),
g_UBNFAST_2e_DeclaresAnnotation(g_UBNFAST_2e_DeclaresAnnotation<'t>),
g_UBNFAST_2e_CatalogAnnotation(g_UBNFAST_2e_CatalogAnnotation<'t>),
g_UBNFAST_2e_LeftAssocAnnotation(g_UBNFAST_2e_LeftAssocAnnotation<'t>),
g_UBNFAST_2e_RightAssocAnnotation(g_UBNFAST_2e_RightAssocAnnotation<'t>),
g_UBNFAST_2e_LongestChoiceAnnotation(g_UBNFAST_2e_LongestChoiceAnnotation<'t>),
g_UBNFAST_2e_UniqueLongestChoiceAnnotation(g_UBNFAST_2e_UniqueLongestChoiceAnnotation<'t>),
g_UBNFAST_2e_NamePredicateAnnotation(g_UBNFAST_2e_NamePredicateAnnotation<'t>),
g_UBNFAST_2e_PredicateAnnotation(g_UBNFAST_2e_PredicateAnnotation<'t>),
g_UBNFAST_2e_PredictiveChoiceAnnotation(g_UBNFAST_2e_PredictiveChoiceAnnotation<'t>),
g_UBNFAST_2e_PrecedenceAnnotation(g_UBNFAST_2e_PrecedenceAnnotation<'t>),
g_UBNFAST_2e_DocAnnotation(g_UBNFAST_2e_DocAnnotation<'t>),
g_UBNFAST_2e_RecoveryAnnotation(g_UBNFAST_2e_RecoveryAnnotation<'t>),
g_UBNFAST_2e_SkipAnnotation(g_UBNFAST_2e_SkipAnnotation<'t>),
g_UBNFAST_2e_CommonFieldAnnotation(g_UBNFAST_2e_CommonFieldAnnotation<'t>),
g_UBNFAST_2e_EnumAnnotation(g_UBNFAST_2e_EnumAnnotation<'t>),
g_UBNFAST_2e_SimpleAnnotation(g_UBNFAST_2e_SimpleAnnotation<'t>),
g_UBNFAST_2e_ChoiceBody(g_UBNFAST_2e_ChoiceBody<'t>),
g_UBNFAST_2e_SequenceBody(g_UBNFAST_2e_SequenceBody<'t>),
g_UBNFAST_2e_AnnotatedElement(g_UBNFAST_2e_AnnotatedElement<'t>),
g_UBNFAST_2e_BoundedQuantifier(g_UBNFAST_2e_BoundedQuantifier<'t>),
g_UBNFAST_2e_OwnedCaptureElement(g_UBNFAST_2e_OwnedCaptureElement<'t>),
g_UBNFAST_2e_ReplayElement(g_UBNFAST_2e_ReplayElement<'t>),
g_UBNFAST_2e_CaptureScopeElement(g_UBNFAST_2e_CaptureScopeElement<'t>),
g_UBNFAST_2e_CommitElement(g_UBNFAST_2e_CommitElement<'t>),
g_UBNFAST_2e_LabelElement(g_UBNFAST_2e_LabelElement<'t>),
g_UBNFAST_2e_CatchElement(g_UBNFAST_2e_CatchElement<'t>),
g_UBNFAST_2e_GroupElement(g_UBNFAST_2e_GroupElement<'t>),
g_UBNFAST_2e_OptionalElement(g_UBNFAST_2e_OptionalElement<'t>),
g_UBNFAST_2e_RepeatElement(g_UBNFAST_2e_RepeatElement<'t>),
g_UBNFAST_2e_ErrorElement(g_UBNFAST_2e_ErrorElement<'t>),
g_UBNFAST_2e_TerminalElement(g_UBNFAST_2e_TerminalElement<'t>),
g_UBNFAST_2e_RuleRefElement(g_UBNFAST_2e_RuleRefElement<'t>),
g_UBNFAST_2e_TypeofElement(g_UBNFAST_2e_TypeofElement<'t>),
g_UBNFAST_2e_DottedIdentifier(g_UBNFAST_2e_DottedIdentifier<'t>),
}
impl<'t> NodeRef<'t> {
/// 型ごとの参照へ分ける。
pub fn get(&self) -> Node<'t> { let (tree, id) = (self.tree, self.id); match tree.kind(id) { KIND_TEXT => Node::Text(tree.text_in(&tree.source, id)), KIND_NULL => Node::Null,
K_g_UBNFAST_2e_UBNFFile => Node::g_UBNFAST_2e_UBNFFile(g_UBNFAST_2e_UBNFFile { tree, id }),
K_g_UBNFAST_2e_ImportDecl => Node::g_UBNFAST_2e_ImportDecl(g_UBNFAST_2e_ImportDecl { tree, id }),
K_g_UBNFAST_2e_GrammarDecl => Node::g_UBNFAST_2e_GrammarDecl(g_UBNFAST_2e_GrammarDecl { tree, id }),
K_g_UBNFAST_2e_GlobalSetting => Node::g_UBNFAST_2e_GlobalSetting(g_UBNFAST_2e_GlobalSetting { tree, id }),
K_g_UBNFAST_2e_StringSettingValue => Node::g_UBNFAST_2e_StringSettingValue(g_UBNFAST_2e_StringSettingValue { tree, id }),
K_g_UBNFAST_2e_BlockSettingValue => Node::g_UBNFAST_2e_BlockSettingValue(g_UBNFAST_2e_BlockSettingValue { tree, id }),
K_g_UBNFAST_2e_KeyValuePair => Node::g_UBNFAST_2e_KeyValuePair(g_UBNFAST_2e_KeyValuePair { tree, id }),
K_g_UBNFAST_2e_TokenDecl => Node::g_UBNFAST_2e_TokenDecl(g_UBNFAST_2e_TokenDecl { tree, id }),
K_g_UBNFAST_2e_DeclarativeTokenValue => Node::g_UBNFAST_2e_DeclarativeTokenValue(g_UBNFAST_2e_DeclarativeTokenValue { tree, id }),
K_g_UBNFAST_2e_LexicalChoice => Node::g_UBNFAST_2e_LexicalChoice(g_UBNFAST_2e_LexicalChoice { tree, id }),
K_g_UBNFAST_2e_LexicalSequence => Node::g_UBNFAST_2e_LexicalSequence(g_UBNFAST_2e_LexicalSequence { tree, id }),
K_g_UBNFAST_2e_LexicalElement => Node::g_UBNFAST_2e_LexicalElement(g_UBNFAST_2e_LexicalElement { tree, id }),
K_g_UBNFAST_2e_LexicalLiteral => Node::g_UBNFAST_2e_LexicalLiteral(g_UBNFAST_2e_LexicalLiteral { tree, id }),
K_g_UBNFAST_2e_LexicalGroup => Node::g_UBNFAST_2e_LexicalGroup(g_UBNFAST_2e_LexicalGroup { tree, id }),
K_g_UBNFAST_2e_LexicalOptional => Node::g_UBNFAST_2e_LexicalOptional(g_UBNFAST_2e_LexicalOptional { tree, id }),
K_g_UBNFAST_2e_LexicalRepeat => Node::g_UBNFAST_2e_LexicalRepeat(g_UBNFAST_2e_LexicalRepeat { tree, id }),
K_g_UBNFAST_2e_LexicalLookahead => Node::g_UBNFAST_2e_LexicalLookahead(g_UBNFAST_2e_LexicalLookahead { tree, id }),
K_g_UBNFAST_2e_LexicalNegativeLookahead => Node::g_UBNFAST_2e_LexicalNegativeLookahead(g_UBNFAST_2e_LexicalNegativeLookahead { tree, id }),
K_g_UBNFAST_2e_LexicalCapture => Node::g_UBNFAST_2e_LexicalCapture(g_UBNFAST_2e_LexicalCapture { tree, id }),
K_g_UBNFAST_2e_LexicalSameAs => Node::g_UBNFAST_2e_LexicalSameAs(g_UBNFAST_2e_LexicalSameAs { tree, id }),
K_g_UBNFAST_2e_LexicalRange => Node::g_UBNFAST_2e_LexicalRange(g_UBNFAST_2e_LexicalRange { tree, id }),
K_g_UBNFAST_2e_LexicalNegation => Node::g_UBNFAST_2e_LexicalNegation(g_UBNFAST_2e_LexicalNegation { tree, id }),
K_g_UBNFAST_2e_LexicalXidIdentifier => Node::g_UBNFAST_2e_LexicalXidIdentifier(g_UBNFAST_2e_LexicalXidIdentifier { tree, id }),
K_g_UBNFAST_2e_LexicalReference => Node::g_UBNFAST_2e_LexicalReference(g_UBNFAST_2e_LexicalReference { tree, id }),
K_g_UBNFAST_2e_UntilExpression => Node::g_UBNFAST_2e_UntilExpression(g_UBNFAST_2e_UntilExpression { tree, id }),
K_g_UBNFAST_2e_NegationExpression => Node::g_UBNFAST_2e_NegationExpression(g_UBNFAST_2e_NegationExpression { tree, id }),
K_g_UBNFAST_2e_LookaheadExpression => Node::g_UBNFAST_2e_LookaheadExpression(g_UBNFAST_2e_LookaheadExpression { tree, id }),
K_g_UBNFAST_2e_NegativeLookaheadExpression => Node::g_UBNFAST_2e_NegativeLookaheadExpression(g_UBNFAST_2e_NegativeLookaheadExpression { tree, id }),
K_g_UBNFAST_2e_CharRangeExpression => Node::g_UBNFAST_2e_CharRangeExpression(g_UBNFAST_2e_CharRangeExpression { tree, id }),
K_g_UBNFAST_2e_CIExpression => Node::g_UBNFAST_2e_CIExpression(g_UBNFAST_2e_CIExpression { tree, id }),
K_g_UBNFAST_2e_AdapterExpression => Node::g_UBNFAST_2e_AdapterExpression(g_UBNFAST_2e_AdapterExpression { tree, id }),
K_g_UBNFAST_2e_AnyExpression => Node::g_UBNFAST_2e_AnyExpression(g_UBNFAST_2e_AnyExpression { tree, id }),
K_g_UBNFAST_2e_EofExpression => Node::g_UBNFAST_2e_EofExpression(g_UBNFAST_2e_EofExpression { tree, id }),
K_g_UBNFAST_2e_EmptyExpression => Node::g_UBNFAST_2e_EmptyExpression(g_UBNFAST_2e_EmptyExpression { tree, id }),
K_g_UBNFAST_2e_RuleDecl => Node::g_UBNFAST_2e_RuleDecl(g_UBNFAST_2e_RuleDecl { tree, id }),
K_g_UBNFAST_2e_RootAnnotation => Node::g_UBNFAST_2e_RootAnnotation(g_UBNFAST_2e_RootAnnotation { tree, id }),
K_g_UBNFAST_2e_MappingAnnotation => Node::g_UBNFAST_2e_MappingAnnotation(g_UBNFAST_2e_MappingAnnotation { tree, id }),
K_g_UBNFAST_2e_EvalAnnotation => Node::g_UBNFAST_2e_EvalAnnotation(g_UBNFAST_2e_EvalAnnotation { tree, id }),
K_g_UBNFAST_2e_EvalParam => Node::g_UBNFAST_2e_EvalParam(g_UBNFAST_2e_EvalParam { tree, id }),
K_g_UBNFAST_2e_WhitespaceAnnotation => Node::g_UBNFAST_2e_WhitespaceAnnotation(g_UBNFAST_2e_WhitespaceAnnotation { tree, id }),
K_g_UBNFAST_2e_LexicalContextAnnotation => Node::g_UBNFAST_2e_LexicalContextAnnotation(g_UBNFAST_2e_LexicalContextAnnotation { tree, id }),
K_g_UBNFAST_2e_InterleaveAnnotation => Node::g_UBNFAST_2e_InterleaveAnnotation(g_UBNFAST_2e_InterleaveAnnotation { tree, id }),
K_g_UBNFAST_2e_BackrefAnnotation => Node::g_UBNFAST_2e_BackrefAnnotation(g_UBNFAST_2e_BackrefAnnotation { tree, id }),
K_g_UBNFAST_2e_ScopeTreeAnnotation => Node::g_UBNFAST_2e_ScopeTreeAnnotation(g_UBNFAST_2e_ScopeTreeAnnotation { tree, id }),
K_g_UBNFAST_2e_DeclaresAnnotation => Node::g_UBNFAST_2e_DeclaresAnnotation(g_UBNFAST_2e_DeclaresAnnotation { tree, id }),
K_g_UBNFAST_2e_CatalogAnnotation => Node::g_UBNFAST_2e_CatalogAnnotation(g_UBNFAST_2e_CatalogAnnotation { tree, id }),
K_g_UBNFAST_2e_LeftAssocAnnotation => Node::g_UBNFAST_2e_LeftAssocAnnotation(g_UBNFAST_2e_LeftAssocAnnotation { tree, id }),
K_g_UBNFAST_2e_RightAssocAnnotation => Node::g_UBNFAST_2e_RightAssocAnnotation(g_UBNFAST_2e_RightAssocAnnotation { tree, id }),
K_g_UBNFAST_2e_LongestChoiceAnnotation => Node::g_UBNFAST_2e_LongestChoiceAnnotation(g_UBNFAST_2e_LongestChoiceAnnotation { tree, id }),
K_g_UBNFAST_2e_UniqueLongestChoiceAnnotation => Node::g_UBNFAST_2e_UniqueLongestChoiceAnnotation(g_UBNFAST_2e_UniqueLongestChoiceAnnotation { tree, id }),
K_g_UBNFAST_2e_NamePredicateAnnotation => Node::g_UBNFAST_2e_NamePredicateAnnotation(g_UBNFAST_2e_NamePredicateAnnotation { tree, id }),
K_g_UBNFAST_2e_PredicateAnnotation => Node::g_UBNFAST_2e_PredicateAnnotation(g_UBNFAST_2e_PredicateAnnotation { tree, id }),
K_g_UBNFAST_2e_PredictiveChoiceAnnotation => Node::g_UBNFAST_2e_PredictiveChoiceAnnotation(g_UBNFAST_2e_PredictiveChoiceAnnotation { tree, id }),
K_g_UBNFAST_2e_PrecedenceAnnotation => Node::g_UBNFAST_2e_PrecedenceAnnotation(g_UBNFAST_2e_PrecedenceAnnotation { tree, id }),
K_g_UBNFAST_2e_DocAnnotation => Node::g_UBNFAST_2e_DocAnnotation(g_UBNFAST_2e_DocAnnotation { tree, id }),
K_g_UBNFAST_2e_RecoveryAnnotation => Node::g_UBNFAST_2e_RecoveryAnnotation(g_UBNFAST_2e_RecoveryAnnotation { tree, id }),
K_g_UBNFAST_2e_SkipAnnotation => Node::g_UBNFAST_2e_SkipAnnotation(g_UBNFAST_2e_SkipAnnotation { tree, id }),
K_g_UBNFAST_2e_CommonFieldAnnotation => Node::g_UBNFAST_2e_CommonFieldAnnotation(g_UBNFAST_2e_CommonFieldAnnotation { tree, id }),
K_g_UBNFAST_2e_EnumAnnotation => Node::g_UBNFAST_2e_EnumAnnotation(g_UBNFAST_2e_EnumAnnotation { tree, id }),
K_g_UBNFAST_2e_SimpleAnnotation => Node::g_UBNFAST_2e_SimpleAnnotation(g_UBNFAST_2e_SimpleAnnotation { tree, id }),
K_g_UBNFAST_2e_ChoiceBody => Node::g_UBNFAST_2e_ChoiceBody(g_UBNFAST_2e_ChoiceBody { tree, id }),
K_g_UBNFAST_2e_SequenceBody => Node::g_UBNFAST_2e_SequenceBody(g_UBNFAST_2e_SequenceBody { tree, id }),
K_g_UBNFAST_2e_AnnotatedElement => Node::g_UBNFAST_2e_AnnotatedElement(g_UBNFAST_2e_AnnotatedElement { tree, id }),
K_g_UBNFAST_2e_BoundedQuantifier => Node::g_UBNFAST_2e_BoundedQuantifier(g_UBNFAST_2e_BoundedQuantifier { tree, id }),
K_g_UBNFAST_2e_OwnedCaptureElement => Node::g_UBNFAST_2e_OwnedCaptureElement(g_UBNFAST_2e_OwnedCaptureElement { tree, id }),
K_g_UBNFAST_2e_ReplayElement => Node::g_UBNFAST_2e_ReplayElement(g_UBNFAST_2e_ReplayElement { tree, id }),
K_g_UBNFAST_2e_CaptureScopeElement => Node::g_UBNFAST_2e_CaptureScopeElement(g_UBNFAST_2e_CaptureScopeElement { tree, id }),
K_g_UBNFAST_2e_CommitElement => Node::g_UBNFAST_2e_CommitElement(g_UBNFAST_2e_CommitElement { tree, id }),
K_g_UBNFAST_2e_LabelElement => Node::g_UBNFAST_2e_LabelElement(g_UBNFAST_2e_LabelElement { tree, id }),
K_g_UBNFAST_2e_CatchElement => Node::g_UBNFAST_2e_CatchElement(g_UBNFAST_2e_CatchElement { tree, id }),
K_g_UBNFAST_2e_GroupElement => Node::g_UBNFAST_2e_GroupElement(g_UBNFAST_2e_GroupElement { tree, id }),
K_g_UBNFAST_2e_OptionalElement => Node::g_UBNFAST_2e_OptionalElement(g_UBNFAST_2e_OptionalElement { tree, id }),
K_g_UBNFAST_2e_RepeatElement => Node::g_UBNFAST_2e_RepeatElement(g_UBNFAST_2e_RepeatElement { tree, id }),
K_g_UBNFAST_2e_ErrorElement => Node::g_UBNFAST_2e_ErrorElement(g_UBNFAST_2e_ErrorElement { tree, id }),
K_g_UBNFAST_2e_TerminalElement => Node::g_UBNFAST_2e_TerminalElement(g_UBNFAST_2e_TerminalElement { tree, id }),
K_g_UBNFAST_2e_RuleRefElement => Node::g_UBNFAST_2e_RuleRefElement(g_UBNFAST_2e_RuleRefElement { tree, id }),
K_g_UBNFAST_2e_TypeofElement => Node::g_UBNFAST_2e_TypeofElement(g_UBNFAST_2e_TypeofElement { tree, id }),
K_g_UBNFAST_2e_DottedIdentifier => Node::g_UBNFAST_2e_DottedIdentifier(g_UBNFAST_2e_DottedIdentifier { tree, id }),
_ => unreachable!("unknown AST node kind"), } }
}
impl<'t> NodeRef<'t> {
    /// Visits immediate typed children in field declaration and list order.
    /// Text, null and missing values are skipped. Each occurrence is visited,
    /// including repeated enum values. No owned AST is needed.
    pub fn for_each_child(&self, mut visit: impl FnMut(Self)) {
        let (tree, id) = (self.tree, self.id);
        let mut child = |id| {
            if id != NONE && tree.kind(id) > KIND_NULL { visit(Self { tree, id }); }
        };
        match tree.kind(id) {
            K_g_UBNFAST_2e_UBNFFile => {
                for &item in tree.items(id, 0) { child(item); }
            }
            K_g_UBNFAST_2e_GrammarDecl => {
                for &item in tree.items(id, 1) { child(item); }
                for &item in tree.items(id, 3) { child(item); }
                for &item in tree.items(id, 5) { child(item); }
                for &item in tree.items(id, 7) { child(item); }
            }
            K_g_UBNFAST_2e_GlobalSetting => {
                child(tree.slot(id, 1));
            }
            K_g_UBNFAST_2e_StringSettingValue => {
                child(tree.slot(id, 0));
            }
            K_g_UBNFAST_2e_BlockSettingValue => {
                for &item in tree.items(id, 0) { child(item); }
            }
            K_g_UBNFAST_2e_TokenDecl => {
                child(tree.slot(id, 1));
            }
            K_g_UBNFAST_2e_DeclarativeTokenValue => {
                child(tree.slot(id, 0));
            }
            K_g_UBNFAST_2e_LexicalChoice => {
                for &item in tree.items(id, 0) { child(item); }
            }
            K_g_UBNFAST_2e_LexicalSequence => {
                for &item in tree.items(id, 0) { child(item); }
            }
            K_g_UBNFAST_2e_LexicalElement => {
                child(tree.slot(id, 0));
                child(tree.slot(id, 2));
            }
            K_g_UBNFAST_2e_LexicalGroup => {
                child(tree.slot(id, 0));
            }
            K_g_UBNFAST_2e_LexicalOptional => {
                child(tree.slot(id, 0));
            }
            K_g_UBNFAST_2e_LexicalRepeat => {
                child(tree.slot(id, 0));
            }
            K_g_UBNFAST_2e_LexicalLookahead => {
                child(tree.slot(id, 0));
            }
            K_g_UBNFAST_2e_LexicalNegativeLookahead => {
                child(tree.slot(id, 0));
            }
            K_g_UBNFAST_2e_LexicalCapture => {
                child(tree.slot(id, 1));
            }
            K_g_UBNFAST_2e_LexicalReference => {
                child(tree.slot(id, 0));
            }
            K_g_UBNFAST_2e_RuleDecl => {
                for &item in tree.items(id, 0) { child(item); }
                child(tree.slot(id, 3));
            }
            K_g_UBNFAST_2e_MappingAnnotation => {
                child(tree.slot(id, 0));
            }
            K_g_UBNFAST_2e_EvalAnnotation => {
                for &item in tree.items(id, 1) { child(item); }
            }
            K_g_UBNFAST_2e_ChoiceBody => {
                for &item in tree.items(id, 0) { child(item); }
            }
            K_g_UBNFAST_2e_SequenceBody => {
                for &item in tree.items(id, 0) { child(item); }
            }
            K_g_UBNFAST_2e_AnnotatedElement => {
                child(tree.slot(id, 0));
                child(tree.slot(id, 2));
                child(tree.slot(id, 3));
                child(tree.slot(id, 5));
            }
            K_g_UBNFAST_2e_OwnedCaptureElement => {
                child(tree.slot(id, 1));
            }
            K_g_UBNFAST_2e_CaptureScopeElement => {
                child(tree.slot(id, 0));
            }
            K_g_UBNFAST_2e_CommitElement => {
                child(tree.slot(id, 0));
            }
            K_g_UBNFAST_2e_LabelElement => {
                child(tree.slot(id, 1));
            }
            K_g_UBNFAST_2e_CatchElement => {
                child(tree.slot(id, 0));
                child(tree.slot(id, 1));
            }
            K_g_UBNFAST_2e_GroupElement => {
                child(tree.slot(id, 0));
            }
            K_g_UBNFAST_2e_OptionalElement => {
                child(tree.slot(id, 0));
            }
            K_g_UBNFAST_2e_RepeatElement => {
                child(tree.slot(id, 0));
            }
            _ => {}
        }
    }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_UBNFFile<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_UBNFFile<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_UBNFFile").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_UBNFFile<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_UBNFFile { self.tree.project_g_UBNFAST_2e_UBNFFile(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_grammars(&self) -> NodeList<'t> { NodeList { tree: self.tree, ids: self.tree.items(self.id, 0) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_ImportDecl<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_ImportDecl<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_ImportDecl").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_ImportDecl<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_ImportDecl { self.tree.project_g_UBNFAST_2e_ImportDecl(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_alias(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
pub fn g_path(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 1)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_GrammarDecl<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_GrammarDecl<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_GrammarDecl").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_GrammarDecl<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_GrammarDecl { self.tree.project_g_UBNFAST_2e_GrammarDecl(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_name(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
pub fn g_imports(&self) -> NodeList<'t> { NodeList { tree: self.tree, ids: self.tree.items(self.id, 1) } }
pub fn g_settings(&self) -> NodeList<'t> { NodeList { tree: self.tree, ids: self.tree.items(self.id, 3) } }
pub fn g_tokens(&self) -> NodeList<'t> { NodeList { tree: self.tree, ids: self.tree.items(self.id, 5) } }
pub fn g_rules(&self) -> NodeList<'t> { NodeList { tree: self.tree, ids: self.tree.items(self.id, 7) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_GlobalSetting<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_GlobalSetting<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_GlobalSetting").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_GlobalSetting<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_GlobalSetting { self.tree.project_g_UBNFAST_2e_GlobalSetting(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_key(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
pub fn g_value(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.tree.slot(self.id, 1) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_StringSettingValue<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_StringSettingValue<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_StringSettingValue").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_StringSettingValue<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_StringSettingValue { self.tree.project_g_UBNFAST_2e_StringSettingValue(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_value(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.tree.slot(self.id, 0) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_BlockSettingValue<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_BlockSettingValue<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_BlockSettingValue").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_BlockSettingValue<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_BlockSettingValue { self.tree.project_g_UBNFAST_2e_BlockSettingValue(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_entries(&self) -> NodeList<'t> { NodeList { tree: self.tree, ids: self.tree.items(self.id, 0) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_KeyValuePair<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_KeyValuePair<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_KeyValuePair").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_KeyValuePair<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_KeyValuePair { self.tree.project_g_UBNFAST_2e_KeyValuePair(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_key(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
pub fn g_value(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 1)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_TokenDecl<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_TokenDecl<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_TokenDecl").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_TokenDecl<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_TokenDecl { self.tree.project_g_UBNFAST_2e_TokenDecl(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_name(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
pub fn g_value(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.tree.slot(self.id, 1) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_DeclarativeTokenValue<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_DeclarativeTokenValue<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_DeclarativeTokenValue").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_DeclarativeTokenValue<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_DeclarativeTokenValue { self.tree.project_g_UBNFAST_2e_DeclarativeTokenValue(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_source(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.tree.slot(self.id, 0) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_LexicalChoice<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_LexicalChoice<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_LexicalChoice").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_LexicalChoice<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_LexicalChoice { self.tree.project_g_UBNFAST_2e_LexicalChoice(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_alternatives(&self) -> NodeList<'t> { NodeList { tree: self.tree, ids: self.tree.items(self.id, 0) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_LexicalSequence<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_LexicalSequence<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_LexicalSequence").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_LexicalSequence<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_LexicalSequence { self.tree.project_g_UBNFAST_2e_LexicalSequence(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_elements(&self) -> NodeList<'t> { NodeList { tree: self.tree, ids: self.tree.items(self.id, 0) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_LexicalElement<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_LexicalElement<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_LexicalElement").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_LexicalElement<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_LexicalElement { self.tree.project_g_UBNFAST_2e_LexicalElement(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_atom(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.tree.slot(self.id, 0) } }
pub fn g_postfix(&self) -> Option<&'t str> { let tree = self.tree; let v = tree.slot(self.id, 1); (v != NONE).then(|| tree.text_in(&tree.source, v)) }
pub fn g_bounds(&self) -> Option<NodeRef<'t>> { let v = self.tree.slot(self.id, 2); (v != NONE).then_some(NodeRef { tree: self.tree, id: v }) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_LexicalLiteral<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_LexicalLiteral<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_LexicalLiteral").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_LexicalLiteral<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_LexicalLiteral { self.tree.project_g_UBNFAST_2e_LexicalLiteral(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_value(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_LexicalGroup<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_LexicalGroup<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_LexicalGroup").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_LexicalGroup<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_LexicalGroup { self.tree.project_g_UBNFAST_2e_LexicalGroup(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_body(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.tree.slot(self.id, 0) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_LexicalOptional<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_LexicalOptional<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_LexicalOptional").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_LexicalOptional<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_LexicalOptional { self.tree.project_g_UBNFAST_2e_LexicalOptional(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_body(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.tree.slot(self.id, 0) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_LexicalRepeat<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_LexicalRepeat<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_LexicalRepeat").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_LexicalRepeat<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_LexicalRepeat { self.tree.project_g_UBNFAST_2e_LexicalRepeat(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_body(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.tree.slot(self.id, 0) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_LexicalLookahead<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_LexicalLookahead<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_LexicalLookahead").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_LexicalLookahead<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_LexicalLookahead { self.tree.project_g_UBNFAST_2e_LexicalLookahead(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_body(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.tree.slot(self.id, 0) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_LexicalNegativeLookahead<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_LexicalNegativeLookahead<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_LexicalNegativeLookahead").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_LexicalNegativeLookahead<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_LexicalNegativeLookahead { self.tree.project_g_UBNFAST_2e_LexicalNegativeLookahead(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_body(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.tree.slot(self.id, 0) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_LexicalCapture<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_LexicalCapture<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_LexicalCapture").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_LexicalCapture<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_LexicalCapture { self.tree.project_g_UBNFAST_2e_LexicalCapture(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_name(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
pub fn g_body(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.tree.slot(self.id, 1) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_LexicalSameAs<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_LexicalSameAs<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_LexicalSameAs").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_LexicalSameAs<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_LexicalSameAs { self.tree.project_g_UBNFAST_2e_LexicalSameAs(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_name(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_LexicalRange<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_LexicalRange<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_LexicalRange").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_LexicalRange<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_LexicalRange { self.tree.project_g_UBNFAST_2e_LexicalRange(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_min(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
pub fn g_max(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 1)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_LexicalNegation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_LexicalNegation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_LexicalNegation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_LexicalNegation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_LexicalNegation { self.tree.project_g_UBNFAST_2e_LexicalNegation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_chars(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_LexicalXidIdentifier<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_LexicalXidIdentifier<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_LexicalXidIdentifier").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_LexicalXidIdentifier<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_LexicalXidIdentifier { self.tree.project_g_UBNFAST_2e_LexicalXidIdentifier(&self.tree.source, &self.tree.nodes[self.id as usize]) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_LexicalReference<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_LexicalReference<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_LexicalReference").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_LexicalReference<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_LexicalReference { self.tree.project_g_UBNFAST_2e_LexicalReference(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_name(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.tree.slot(self.id, 0) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_UntilExpression<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_UntilExpression<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_UntilExpression").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_UntilExpression<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_UntilExpression { self.tree.project_g_UBNFAST_2e_UntilExpression(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_terminator(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_NegationExpression<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_NegationExpression<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_NegationExpression").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_NegationExpression<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_NegationExpression { self.tree.project_g_UBNFAST_2e_NegationExpression(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_chars(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_LookaheadExpression<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_LookaheadExpression<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_LookaheadExpression").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_LookaheadExpression<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_LookaheadExpression { self.tree.project_g_UBNFAST_2e_LookaheadExpression(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_pattern(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_NegativeLookaheadExpression<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_NegativeLookaheadExpression<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_NegativeLookaheadExpression").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_NegativeLookaheadExpression<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_NegativeLookaheadExpression { self.tree.project_g_UBNFAST_2e_NegativeLookaheadExpression(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_pattern(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_CharRangeExpression<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_CharRangeExpression<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_CharRangeExpression").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_CharRangeExpression<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_CharRangeExpression { self.tree.project_g_UBNFAST_2e_CharRangeExpression(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_min(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
pub fn g_max(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 1)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_CIExpression<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_CIExpression<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_CIExpression").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_CIExpression<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_CIExpression { self.tree.project_g_UBNFAST_2e_CIExpression(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_word(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_AdapterExpression<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_AdapterExpression<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_AdapterExpression").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_AdapterExpression<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_AdapterExpression { self.tree.project_g_UBNFAST_2e_AdapterExpression(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_id(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
pub fn g_version(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 1)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_AnyExpression<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_AnyExpression<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_AnyExpression").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_AnyExpression<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_AnyExpression { self.tree.project_g_UBNFAST_2e_AnyExpression(&self.tree.source, &self.tree.nodes[self.id as usize]) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_EofExpression<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_EofExpression<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_EofExpression").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_EofExpression<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_EofExpression { self.tree.project_g_UBNFAST_2e_EofExpression(&self.tree.source, &self.tree.nodes[self.id as usize]) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_EmptyExpression<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_EmptyExpression<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_EmptyExpression").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_EmptyExpression<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_EmptyExpression { self.tree.project_g_UBNFAST_2e_EmptyExpression(&self.tree.source, &self.tree.nodes[self.id as usize]) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_RuleDecl<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_RuleDecl<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_RuleDecl").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_RuleDecl<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_RuleDecl { self.tree.project_g_UBNFAST_2e_RuleDecl(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_annotations(&self) -> NodeList<'t> { NodeList { tree: self.tree, ids: self.tree.items(self.id, 0) } }
pub fn g_name(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 2)) }
pub fn g_body(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.tree.slot(self.id, 3) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_RootAnnotation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_RootAnnotation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_RootAnnotation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_RootAnnotation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_RootAnnotation { self.tree.project_g_UBNFAST_2e_RootAnnotation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_MappingAnnotation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_MappingAnnotation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_MappingAnnotation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_MappingAnnotation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_MappingAnnotation { self.tree.project_g_UBNFAST_2e_MappingAnnotation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_className(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.tree.slot(self.id, 0) } }
pub fn g_paramNames(&self) -> TextList<'t> { TextList { tree: self.tree, ids: self.tree.items(self.id, 1) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_EvalAnnotation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_EvalAnnotation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_EvalAnnotation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_EvalAnnotation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_EvalAnnotation { self.tree.project_g_UBNFAST_2e_EvalAnnotation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_kind(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
pub fn g_params(&self) -> NodeList<'t> { NodeList { tree: self.tree, ids: self.tree.items(self.id, 1) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_EvalParam<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_EvalParam<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_EvalParam").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_EvalParam<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_EvalParam { self.tree.project_g_UBNFAST_2e_EvalParam(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_key(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
pub fn g_value(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 1)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_WhitespaceAnnotation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_WhitespaceAnnotation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_WhitespaceAnnotation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_WhitespaceAnnotation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_WhitespaceAnnotation { self.tree.project_g_UBNFAST_2e_WhitespaceAnnotation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_style(&self) -> Option<&'t str> { let tree = self.tree; let v = tree.slot(self.id, 0); (v != NONE).then(|| tree.text_in(&tree.source, v)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_LexicalContextAnnotation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_LexicalContextAnnotation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_LexicalContextAnnotation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_LexicalContextAnnotation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_LexicalContextAnnotation { self.tree.project_g_UBNFAST_2e_LexicalContextAnnotation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_tokens(&self) -> TextList<'t> { TextList { tree: self.tree, ids: self.tree.items(self.id, 0) } }
pub fn g_literals(&self) -> TextList<'t> { TextList { tree: self.tree, ids: self.tree.items(self.id, 2) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_InterleaveAnnotation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_InterleaveAnnotation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_InterleaveAnnotation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_InterleaveAnnotation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_InterleaveAnnotation { self.tree.project_g_UBNFAST_2e_InterleaveAnnotation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_profile(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_BackrefAnnotation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_BackrefAnnotation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_BackrefAnnotation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_BackrefAnnotation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_BackrefAnnotation { self.tree.project_g_UBNFAST_2e_BackrefAnnotation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_name(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_ScopeTreeAnnotation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_ScopeTreeAnnotation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_ScopeTreeAnnotation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_ScopeTreeAnnotation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_ScopeTreeAnnotation { self.tree.project_g_UBNFAST_2e_ScopeTreeAnnotation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_mode(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_DeclaresAnnotation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_DeclaresAnnotation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_DeclaresAnnotation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_DeclaresAnnotation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_DeclaresAnnotation { self.tree.project_g_UBNFAST_2e_DeclaresAnnotation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_symbol(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
pub fn g_description(&self) -> Option<&'t str> { let tree = self.tree; let v = tree.slot(self.id, 1); (v != NONE).then(|| tree.text_in(&tree.source, v)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_CatalogAnnotation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_CatalogAnnotation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_CatalogAnnotation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_CatalogAnnotation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_CatalogAnnotation { self.tree.project_g_UBNFAST_2e_CatalogAnnotation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_context(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_LeftAssocAnnotation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_LeftAssocAnnotation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_LeftAssocAnnotation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_LeftAssocAnnotation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_LeftAssocAnnotation { self.tree.project_g_UBNFAST_2e_LeftAssocAnnotation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_RightAssocAnnotation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_RightAssocAnnotation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_RightAssocAnnotation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_RightAssocAnnotation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_RightAssocAnnotation { self.tree.project_g_UBNFAST_2e_RightAssocAnnotation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_LongestChoiceAnnotation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_LongestChoiceAnnotation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_LongestChoiceAnnotation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_LongestChoiceAnnotation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_LongestChoiceAnnotation { self.tree.project_g_UBNFAST_2e_LongestChoiceAnnotation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_UniqueLongestChoiceAnnotation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_UniqueLongestChoiceAnnotation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_UniqueLongestChoiceAnnotation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_UniqueLongestChoiceAnnotation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_UniqueLongestChoiceAnnotation { self.tree.project_g_UBNFAST_2e_UniqueLongestChoiceAnnotation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_NamePredicateAnnotation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_NamePredicateAnnotation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_NamePredicateAnnotation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_NamePredicateAnnotation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_NamePredicateAnnotation { self.tree.project_g_UBNFAST_2e_NamePredicateAnnotation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_snapshot(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
pub fn g_version(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 1)) }
pub fn g_name(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 2)) }
pub fn g_kind(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 3)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_PredicateAnnotation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_PredicateAnnotation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_PredicateAnnotation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_PredicateAnnotation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_PredicateAnnotation { self.tree.project_g_UBNFAST_2e_PredicateAnnotation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_name(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_PredictiveChoiceAnnotation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_PredictiveChoiceAnnotation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_PredictiveChoiceAnnotation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_PredictiveChoiceAnnotation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_PredictiveChoiceAnnotation { self.tree.project_g_UBNFAST_2e_PredictiveChoiceAnnotation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_PrecedenceAnnotation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_PrecedenceAnnotation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_PrecedenceAnnotation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_PrecedenceAnnotation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_PrecedenceAnnotation { self.tree.project_g_UBNFAST_2e_PrecedenceAnnotation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_level(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_DocAnnotation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_DocAnnotation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_DocAnnotation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_DocAnnotation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_DocAnnotation { self.tree.project_g_UBNFAST_2e_DocAnnotation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_text(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_RecoveryAnnotation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_RecoveryAnnotation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_RecoveryAnnotation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_RecoveryAnnotation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_RecoveryAnnotation { self.tree.project_g_UBNFAST_2e_RecoveryAnnotation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_mode(&self) -> Option<&'t str> { let tree = self.tree; let v = tree.slot(self.id, 0); (v != NONE).then(|| tree.text_in(&tree.source, v)) }
pub fn g_syncTokens(&self) -> Option<&'t str> { let tree = self.tree; let v = tree.slot(self.id, 1); (v != NONE).then(|| tree.text_in(&tree.source, v)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_SkipAnnotation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_SkipAnnotation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_SkipAnnotation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_SkipAnnotation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_SkipAnnotation { self.tree.project_g_UBNFAST_2e_SkipAnnotation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_CommonFieldAnnotation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_CommonFieldAnnotation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_CommonFieldAnnotation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_CommonFieldAnnotation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_CommonFieldAnnotation { self.tree.project_g_UBNFAST_2e_CommonFieldAnnotation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_fieldNames(&self) -> TextList<'t> { TextList { tree: self.tree, ids: self.tree.items(self.id, 0) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_EnumAnnotation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_EnumAnnotation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_EnumAnnotation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_EnumAnnotation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_EnumAnnotation { self.tree.project_g_UBNFAST_2e_EnumAnnotation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_SimpleAnnotation<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_SimpleAnnotation<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_SimpleAnnotation").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_SimpleAnnotation<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_SimpleAnnotation { self.tree.project_g_UBNFAST_2e_SimpleAnnotation(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_name(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_ChoiceBody<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_ChoiceBody<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_ChoiceBody").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_ChoiceBody<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_ChoiceBody { self.tree.project_g_UBNFAST_2e_ChoiceBody(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_alternatives(&self) -> NodeList<'t> { NodeList { tree: self.tree, ids: self.tree.items(self.id, 0) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_SequenceBody<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_SequenceBody<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_SequenceBody").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_SequenceBody<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_SequenceBody { self.tree.project_g_UBNFAST_2e_SequenceBody(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_elements(&self) -> NodeList<'t> { NodeList { tree: self.tree, ids: self.tree.items(self.id, 0) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_AnnotatedElement<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_AnnotatedElement<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_AnnotatedElement").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_AnnotatedElement<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_AnnotatedElement { self.tree.project_g_UBNFAST_2e_AnnotatedElement(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_element(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.tree.slot(self.id, 0) } }
pub fn g_postfix(&self) -> Option<&'t str> { let tree = self.tree; let v = tree.slot(self.id, 1); (v != NONE).then(|| tree.text_in(&tree.source, v)) }
pub fn g_bounds(&self) -> Option<NodeRef<'t>> { let v = self.tree.slot(self.id, 2); (v != NONE).then_some(NodeRef { tree: self.tree, id: v }) }
pub fn g_separator(&self) -> Option<NodeRef<'t>> { let v = self.tree.slot(self.id, 3); (v != NONE).then_some(NodeRef { tree: self.tree, id: v }) }
pub fn g_captureName(&self) -> Option<&'t str> { let tree = self.tree; let v = tree.slot(self.id, 4); (v != NONE).then(|| tree.text_in(&tree.source, v)) }
pub fn g_typeofConstraint(&self) -> Option<NodeRef<'t>> { let v = self.tree.slot(self.id, 5); (v != NONE).then_some(NodeRef { tree: self.tree, id: v }) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_BoundedQuantifier<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_BoundedQuantifier<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_BoundedQuantifier").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_BoundedQuantifier<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_BoundedQuantifier { self.tree.project_g_UBNFAST_2e_BoundedQuantifier(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_min(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
pub fn g_open(&self) -> Option<&'t str> { let tree = self.tree; let v = tree.slot(self.id, 1); (v != NONE).then(|| tree.text_in(&tree.source, v)) }
pub fn g_max(&self) -> Option<&'t str> { let tree = self.tree; let v = tree.slot(self.id, 2); (v != NONE).then(|| tree.text_in(&tree.source, v)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_OwnedCaptureElement<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_OwnedCaptureElement<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_OwnedCaptureElement").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_OwnedCaptureElement<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_OwnedCaptureElement { self.tree.project_g_UBNFAST_2e_OwnedCaptureElement(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_name(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
pub fn g_body(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.tree.slot(self.id, 1) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_ReplayElement<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_ReplayElement<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_ReplayElement").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_ReplayElement<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_ReplayElement { self.tree.project_g_UBNFAST_2e_ReplayElement(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_name(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_CaptureScopeElement<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_CaptureScopeElement<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_CaptureScopeElement").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_CaptureScopeElement<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_CaptureScopeElement { self.tree.project_g_UBNFAST_2e_CaptureScopeElement(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_body(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.tree.slot(self.id, 0) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_CommitElement<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_CommitElement<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_CommitElement").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_CommitElement<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_CommitElement { self.tree.project_g_UBNFAST_2e_CommitElement(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_body(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.tree.slot(self.id, 0) } }
pub fn g_message(&self) -> Option<&'t str> { let tree = self.tree; let v = tree.slot(self.id, 1); (v != NONE).then(|| tree.text_in(&tree.source, v)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_LabelElement<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_LabelElement<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_LabelElement").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_LabelElement<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_LabelElement { self.tree.project_g_UBNFAST_2e_LabelElement(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_label(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
pub fn g_body(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.tree.slot(self.id, 1) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_CatchElement<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_CatchElement<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_CatchElement").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_CatchElement<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_CatchElement { self.tree.project_g_UBNFAST_2e_CatchElement(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_body(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.tree.slot(self.id, 0) } }
pub fn g_alternative(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.tree.slot(self.id, 1) } }
pub fn g_labels(&self) -> TextList<'t> { TextList { tree: self.tree, ids: self.tree.items(self.id, 2) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_GroupElement<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_GroupElement<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_GroupElement").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_GroupElement<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_GroupElement { self.tree.project_g_UBNFAST_2e_GroupElement(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_body(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.tree.slot(self.id, 0) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_OptionalElement<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_OptionalElement<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_OptionalElement").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_OptionalElement<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_OptionalElement { self.tree.project_g_UBNFAST_2e_OptionalElement(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_body(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.tree.slot(self.id, 0) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_RepeatElement<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_RepeatElement<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_RepeatElement").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_RepeatElement<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_RepeatElement { self.tree.project_g_UBNFAST_2e_RepeatElement(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_body(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.tree.slot(self.id, 0) } }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_ErrorElement<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_ErrorElement<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_ErrorElement").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_ErrorElement<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_ErrorElement { self.tree.project_g_UBNFAST_2e_ErrorElement(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_message(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_TerminalElement<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_TerminalElement<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_TerminalElement").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_TerminalElement<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_TerminalElement { self.tree.project_g_UBNFAST_2e_TerminalElement(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_value(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_RuleRefElement<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_RuleRefElement<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_RuleRefElement").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_RuleRefElement<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_RuleRefElement { self.tree.project_g_UBNFAST_2e_RuleRefElement(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_namespace(&self) -> TextList<'t> { TextList { tree: self.tree, ids: self.tree.items(self.id, 0) } }
pub fn g_name(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 2)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_TypeofElement<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_TypeofElement<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_TypeofElement").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_TypeofElement<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_TypeofElement { self.tree.project_g_UBNFAST_2e_TypeofElement(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_captureName(&self) -> &'t str { let tree = self.tree; tree.text_in(&tree.source, tree.slot(self.id, 0)) }
}
#[derive(Clone, Copy)] pub struct g_UBNFAST_2e_DottedIdentifier<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_UBNFAST_2e_DottedIdentifier<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_UBNFAST_2e_DottedIdentifier").field("id", &self.id).finish() } }
impl<'t> g_UBNFAST_2e_DottedIdentifier<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_UBNFAST_2e_DottedIdentifier { self.tree.project_g_UBNFAST_2e_DottedIdentifier(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_parts(&self) -> TextList<'t> { TextList { tree: self.tree, ids: self.tree.items(self.id, 0) } }
}
impl AstTree {
/// 節点を所有 `Ast` へ写す。`source` は Text の byte 範囲を読む入力。
#[doc(hidden)] pub fn project(&self, source: &str, id: u32) -> super::Ast { let node = self.nodes[id as usize]; match node.kind { KIND_TEXT => super::Ast::Text(source[node.a as usize..node.b as usize].to_owned()), KIND_NULL => super::Ast::Null,
K_g_UBNFAST_2e_UBNFFile => super::Ast::g_UBNFAST_2e_UBNFFile(self.project_g_UBNFAST_2e_UBNFFile(source, &node)),
K_g_UBNFAST_2e_ImportDecl => super::Ast::g_UBNFAST_2e_ImportDecl(self.project_g_UBNFAST_2e_ImportDecl(source, &node)),
K_g_UBNFAST_2e_GrammarDecl => super::Ast::g_UBNFAST_2e_GrammarDecl(self.project_g_UBNFAST_2e_GrammarDecl(source, &node)),
K_g_UBNFAST_2e_GlobalSetting => super::Ast::g_UBNFAST_2e_GlobalSetting(self.project_g_UBNFAST_2e_GlobalSetting(source, &node)),
K_g_UBNFAST_2e_StringSettingValue => super::Ast::g_UBNFAST_2e_StringSettingValue(self.project_g_UBNFAST_2e_StringSettingValue(source, &node)),
K_g_UBNFAST_2e_BlockSettingValue => super::Ast::g_UBNFAST_2e_BlockSettingValue(self.project_g_UBNFAST_2e_BlockSettingValue(source, &node)),
K_g_UBNFAST_2e_KeyValuePair => super::Ast::g_UBNFAST_2e_KeyValuePair(self.project_g_UBNFAST_2e_KeyValuePair(source, &node)),
K_g_UBNFAST_2e_TokenDecl => super::Ast::g_UBNFAST_2e_TokenDecl(self.project_g_UBNFAST_2e_TokenDecl(source, &node)),
K_g_UBNFAST_2e_DeclarativeTokenValue => super::Ast::g_UBNFAST_2e_DeclarativeTokenValue(self.project_g_UBNFAST_2e_DeclarativeTokenValue(source, &node)),
K_g_UBNFAST_2e_LexicalChoice => super::Ast::g_UBNFAST_2e_LexicalChoice(self.project_g_UBNFAST_2e_LexicalChoice(source, &node)),
K_g_UBNFAST_2e_LexicalSequence => super::Ast::g_UBNFAST_2e_LexicalSequence(self.project_g_UBNFAST_2e_LexicalSequence(source, &node)),
K_g_UBNFAST_2e_LexicalElement => super::Ast::g_UBNFAST_2e_LexicalElement(self.project_g_UBNFAST_2e_LexicalElement(source, &node)),
K_g_UBNFAST_2e_LexicalLiteral => super::Ast::g_UBNFAST_2e_LexicalLiteral(self.project_g_UBNFAST_2e_LexicalLiteral(source, &node)),
K_g_UBNFAST_2e_LexicalGroup => super::Ast::g_UBNFAST_2e_LexicalGroup(self.project_g_UBNFAST_2e_LexicalGroup(source, &node)),
K_g_UBNFAST_2e_LexicalOptional => super::Ast::g_UBNFAST_2e_LexicalOptional(self.project_g_UBNFAST_2e_LexicalOptional(source, &node)),
K_g_UBNFAST_2e_LexicalRepeat => super::Ast::g_UBNFAST_2e_LexicalRepeat(self.project_g_UBNFAST_2e_LexicalRepeat(source, &node)),
K_g_UBNFAST_2e_LexicalLookahead => super::Ast::g_UBNFAST_2e_LexicalLookahead(self.project_g_UBNFAST_2e_LexicalLookahead(source, &node)),
K_g_UBNFAST_2e_LexicalNegativeLookahead => super::Ast::g_UBNFAST_2e_LexicalNegativeLookahead(self.project_g_UBNFAST_2e_LexicalNegativeLookahead(source, &node)),
K_g_UBNFAST_2e_LexicalCapture => super::Ast::g_UBNFAST_2e_LexicalCapture(self.project_g_UBNFAST_2e_LexicalCapture(source, &node)),
K_g_UBNFAST_2e_LexicalSameAs => super::Ast::g_UBNFAST_2e_LexicalSameAs(self.project_g_UBNFAST_2e_LexicalSameAs(source, &node)),
K_g_UBNFAST_2e_LexicalRange => super::Ast::g_UBNFAST_2e_LexicalRange(self.project_g_UBNFAST_2e_LexicalRange(source, &node)),
K_g_UBNFAST_2e_LexicalNegation => super::Ast::g_UBNFAST_2e_LexicalNegation(self.project_g_UBNFAST_2e_LexicalNegation(source, &node)),
K_g_UBNFAST_2e_LexicalXidIdentifier => super::Ast::g_UBNFAST_2e_LexicalXidIdentifier(self.project_g_UBNFAST_2e_LexicalXidIdentifier(source, &node)),
K_g_UBNFAST_2e_LexicalReference => super::Ast::g_UBNFAST_2e_LexicalReference(self.project_g_UBNFAST_2e_LexicalReference(source, &node)),
K_g_UBNFAST_2e_UntilExpression => super::Ast::g_UBNFAST_2e_UntilExpression(self.project_g_UBNFAST_2e_UntilExpression(source, &node)),
K_g_UBNFAST_2e_NegationExpression => super::Ast::g_UBNFAST_2e_NegationExpression(self.project_g_UBNFAST_2e_NegationExpression(source, &node)),
K_g_UBNFAST_2e_LookaheadExpression => super::Ast::g_UBNFAST_2e_LookaheadExpression(self.project_g_UBNFAST_2e_LookaheadExpression(source, &node)),
K_g_UBNFAST_2e_NegativeLookaheadExpression => super::Ast::g_UBNFAST_2e_NegativeLookaheadExpression(self.project_g_UBNFAST_2e_NegativeLookaheadExpression(source, &node)),
K_g_UBNFAST_2e_CharRangeExpression => super::Ast::g_UBNFAST_2e_CharRangeExpression(self.project_g_UBNFAST_2e_CharRangeExpression(source, &node)),
K_g_UBNFAST_2e_CIExpression => super::Ast::g_UBNFAST_2e_CIExpression(self.project_g_UBNFAST_2e_CIExpression(source, &node)),
K_g_UBNFAST_2e_AdapterExpression => super::Ast::g_UBNFAST_2e_AdapterExpression(self.project_g_UBNFAST_2e_AdapterExpression(source, &node)),
K_g_UBNFAST_2e_AnyExpression => super::Ast::g_UBNFAST_2e_AnyExpression(self.project_g_UBNFAST_2e_AnyExpression(source, &node)),
K_g_UBNFAST_2e_EofExpression => super::Ast::g_UBNFAST_2e_EofExpression(self.project_g_UBNFAST_2e_EofExpression(source, &node)),
K_g_UBNFAST_2e_EmptyExpression => super::Ast::g_UBNFAST_2e_EmptyExpression(self.project_g_UBNFAST_2e_EmptyExpression(source, &node)),
K_g_UBNFAST_2e_RuleDecl => super::Ast::g_UBNFAST_2e_RuleDecl(self.project_g_UBNFAST_2e_RuleDecl(source, &node)),
K_g_UBNFAST_2e_RootAnnotation => super::Ast::g_UBNFAST_2e_RootAnnotation(self.project_g_UBNFAST_2e_RootAnnotation(source, &node)),
K_g_UBNFAST_2e_MappingAnnotation => super::Ast::g_UBNFAST_2e_MappingAnnotation(self.project_g_UBNFAST_2e_MappingAnnotation(source, &node)),
K_g_UBNFAST_2e_EvalAnnotation => super::Ast::g_UBNFAST_2e_EvalAnnotation(self.project_g_UBNFAST_2e_EvalAnnotation(source, &node)),
K_g_UBNFAST_2e_EvalParam => super::Ast::g_UBNFAST_2e_EvalParam(self.project_g_UBNFAST_2e_EvalParam(source, &node)),
K_g_UBNFAST_2e_WhitespaceAnnotation => super::Ast::g_UBNFAST_2e_WhitespaceAnnotation(self.project_g_UBNFAST_2e_WhitespaceAnnotation(source, &node)),
K_g_UBNFAST_2e_LexicalContextAnnotation => super::Ast::g_UBNFAST_2e_LexicalContextAnnotation(self.project_g_UBNFAST_2e_LexicalContextAnnotation(source, &node)),
K_g_UBNFAST_2e_InterleaveAnnotation => super::Ast::g_UBNFAST_2e_InterleaveAnnotation(self.project_g_UBNFAST_2e_InterleaveAnnotation(source, &node)),
K_g_UBNFAST_2e_BackrefAnnotation => super::Ast::g_UBNFAST_2e_BackrefAnnotation(self.project_g_UBNFAST_2e_BackrefAnnotation(source, &node)),
K_g_UBNFAST_2e_ScopeTreeAnnotation => super::Ast::g_UBNFAST_2e_ScopeTreeAnnotation(self.project_g_UBNFAST_2e_ScopeTreeAnnotation(source, &node)),
K_g_UBNFAST_2e_DeclaresAnnotation => super::Ast::g_UBNFAST_2e_DeclaresAnnotation(self.project_g_UBNFAST_2e_DeclaresAnnotation(source, &node)),
K_g_UBNFAST_2e_CatalogAnnotation => super::Ast::g_UBNFAST_2e_CatalogAnnotation(self.project_g_UBNFAST_2e_CatalogAnnotation(source, &node)),
K_g_UBNFAST_2e_LeftAssocAnnotation => super::Ast::g_UBNFAST_2e_LeftAssocAnnotation(self.project_g_UBNFAST_2e_LeftAssocAnnotation(source, &node)),
K_g_UBNFAST_2e_RightAssocAnnotation => super::Ast::g_UBNFAST_2e_RightAssocAnnotation(self.project_g_UBNFAST_2e_RightAssocAnnotation(source, &node)),
K_g_UBNFAST_2e_LongestChoiceAnnotation => super::Ast::g_UBNFAST_2e_LongestChoiceAnnotation(self.project_g_UBNFAST_2e_LongestChoiceAnnotation(source, &node)),
K_g_UBNFAST_2e_UniqueLongestChoiceAnnotation => super::Ast::g_UBNFAST_2e_UniqueLongestChoiceAnnotation(self.project_g_UBNFAST_2e_UniqueLongestChoiceAnnotation(source, &node)),
K_g_UBNFAST_2e_NamePredicateAnnotation => super::Ast::g_UBNFAST_2e_NamePredicateAnnotation(self.project_g_UBNFAST_2e_NamePredicateAnnotation(source, &node)),
K_g_UBNFAST_2e_PredicateAnnotation => super::Ast::g_UBNFAST_2e_PredicateAnnotation(self.project_g_UBNFAST_2e_PredicateAnnotation(source, &node)),
K_g_UBNFAST_2e_PredictiveChoiceAnnotation => super::Ast::g_UBNFAST_2e_PredictiveChoiceAnnotation(self.project_g_UBNFAST_2e_PredictiveChoiceAnnotation(source, &node)),
K_g_UBNFAST_2e_PrecedenceAnnotation => super::Ast::g_UBNFAST_2e_PrecedenceAnnotation(self.project_g_UBNFAST_2e_PrecedenceAnnotation(source, &node)),
K_g_UBNFAST_2e_DocAnnotation => super::Ast::g_UBNFAST_2e_DocAnnotation(self.project_g_UBNFAST_2e_DocAnnotation(source, &node)),
K_g_UBNFAST_2e_RecoveryAnnotation => super::Ast::g_UBNFAST_2e_RecoveryAnnotation(self.project_g_UBNFAST_2e_RecoveryAnnotation(source, &node)),
K_g_UBNFAST_2e_SkipAnnotation => super::Ast::g_UBNFAST_2e_SkipAnnotation(self.project_g_UBNFAST_2e_SkipAnnotation(source, &node)),
K_g_UBNFAST_2e_CommonFieldAnnotation => super::Ast::g_UBNFAST_2e_CommonFieldAnnotation(self.project_g_UBNFAST_2e_CommonFieldAnnotation(source, &node)),
K_g_UBNFAST_2e_EnumAnnotation => super::Ast::g_UBNFAST_2e_EnumAnnotation(self.project_g_UBNFAST_2e_EnumAnnotation(source, &node)),
K_g_UBNFAST_2e_SimpleAnnotation => super::Ast::g_UBNFAST_2e_SimpleAnnotation(self.project_g_UBNFAST_2e_SimpleAnnotation(source, &node)),
K_g_UBNFAST_2e_ChoiceBody => super::Ast::g_UBNFAST_2e_ChoiceBody(self.project_g_UBNFAST_2e_ChoiceBody(source, &node)),
K_g_UBNFAST_2e_SequenceBody => super::Ast::g_UBNFAST_2e_SequenceBody(self.project_g_UBNFAST_2e_SequenceBody(source, &node)),
K_g_UBNFAST_2e_AnnotatedElement => super::Ast::g_UBNFAST_2e_AnnotatedElement(self.project_g_UBNFAST_2e_AnnotatedElement(source, &node)),
K_g_UBNFAST_2e_BoundedQuantifier => super::Ast::g_UBNFAST_2e_BoundedQuantifier(self.project_g_UBNFAST_2e_BoundedQuantifier(source, &node)),
K_g_UBNFAST_2e_OwnedCaptureElement => super::Ast::g_UBNFAST_2e_OwnedCaptureElement(self.project_g_UBNFAST_2e_OwnedCaptureElement(source, &node)),
K_g_UBNFAST_2e_ReplayElement => super::Ast::g_UBNFAST_2e_ReplayElement(self.project_g_UBNFAST_2e_ReplayElement(source, &node)),
K_g_UBNFAST_2e_CaptureScopeElement => super::Ast::g_UBNFAST_2e_CaptureScopeElement(self.project_g_UBNFAST_2e_CaptureScopeElement(source, &node)),
K_g_UBNFAST_2e_CommitElement => super::Ast::g_UBNFAST_2e_CommitElement(self.project_g_UBNFAST_2e_CommitElement(source, &node)),
K_g_UBNFAST_2e_LabelElement => super::Ast::g_UBNFAST_2e_LabelElement(self.project_g_UBNFAST_2e_LabelElement(source, &node)),
K_g_UBNFAST_2e_CatchElement => super::Ast::g_UBNFAST_2e_CatchElement(self.project_g_UBNFAST_2e_CatchElement(source, &node)),
K_g_UBNFAST_2e_GroupElement => super::Ast::g_UBNFAST_2e_GroupElement(self.project_g_UBNFAST_2e_GroupElement(source, &node)),
K_g_UBNFAST_2e_OptionalElement => super::Ast::g_UBNFAST_2e_OptionalElement(self.project_g_UBNFAST_2e_OptionalElement(source, &node)),
K_g_UBNFAST_2e_RepeatElement => super::Ast::g_UBNFAST_2e_RepeatElement(self.project_g_UBNFAST_2e_RepeatElement(source, &node)),
K_g_UBNFAST_2e_ErrorElement => super::Ast::g_UBNFAST_2e_ErrorElement(self.project_g_UBNFAST_2e_ErrorElement(source, &node)),
K_g_UBNFAST_2e_TerminalElement => super::Ast::g_UBNFAST_2e_TerminalElement(self.project_g_UBNFAST_2e_TerminalElement(source, &node)),
K_g_UBNFAST_2e_RuleRefElement => super::Ast::g_UBNFAST_2e_RuleRefElement(self.project_g_UBNFAST_2e_RuleRefElement(source, &node)),
K_g_UBNFAST_2e_TypeofElement => super::Ast::g_UBNFAST_2e_TypeofElement(self.project_g_UBNFAST_2e_TypeofElement(source, &node)),
K_g_UBNFAST_2e_DottedIdentifier => super::Ast::g_UBNFAST_2e_DottedIdentifier(self.project_g_UBNFAST_2e_DottedIdentifier(source, &node)),
_ => unreachable!("unknown AST node kind"), } }
fn project_g_UBNFAST_2e_UBNFFile(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_UBNFFile { let f = &self.slots[node.a as usize..node.a as usize + 2]; super::g_UBNFAST_2e_UBNFFile { span: span_of(node), node_id: node.node_id as usize,
g_grammars: self.list_at(f[0], f[1]).iter().map(|&v| self.project(source, v)).collect(),
} }
fn project_g_UBNFAST_2e_ImportDecl(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_ImportDecl { let f = &self.slots[node.a as usize..node.a as usize + 2]; super::g_UBNFAST_2e_ImportDecl { span: span_of(node), node_id: node.node_id as usize,
g_alias: self.text_in(source, f[0]).to_owned(),
g_path: self.text_in(source, f[1]).to_owned(),
} }
fn project_g_UBNFAST_2e_GrammarDecl(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_GrammarDecl { let f = &self.slots[node.a as usize..node.a as usize + 9]; super::g_UBNFAST_2e_GrammarDecl { span: span_of(node), node_id: node.node_id as usize,
g_name: self.text_in(source, f[0]).to_owned(),
g_imports: self.list_at(f[1], f[2]).iter().map(|&v| self.project(source, v)).collect(),
g_settings: self.list_at(f[3], f[4]).iter().map(|&v| self.project(source, v)).collect(),
g_tokens: self.list_at(f[5], f[6]).iter().map(|&v| self.project(source, v)).collect(),
g_rules: self.list_at(f[7], f[8]).iter().map(|&v| self.project(source, v)).collect(),
} }
fn project_g_UBNFAST_2e_GlobalSetting(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_GlobalSetting { let f = &self.slots[node.a as usize..node.a as usize + 2]; super::g_UBNFAST_2e_GlobalSetting { span: span_of(node), node_id: node.node_id as usize,
g_key: self.text_in(source, f[0]).to_owned(),
g_value: Box::new(self.project(source, f[1])),
} }
fn project_g_UBNFAST_2e_StringSettingValue(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_StringSettingValue { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_StringSettingValue { span: span_of(node), node_id: node.node_id as usize,
g_value: Box::new(self.project(source, f[0])),
} }
fn project_g_UBNFAST_2e_BlockSettingValue(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_BlockSettingValue { let f = &self.slots[node.a as usize..node.a as usize + 2]; super::g_UBNFAST_2e_BlockSettingValue { span: span_of(node), node_id: node.node_id as usize,
g_entries: self.list_at(f[0], f[1]).iter().map(|&v| self.project(source, v)).collect(),
} }
fn project_g_UBNFAST_2e_KeyValuePair(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_KeyValuePair { let f = &self.slots[node.a as usize..node.a as usize + 2]; super::g_UBNFAST_2e_KeyValuePair { span: span_of(node), node_id: node.node_id as usize,
g_key: self.text_in(source, f[0]).to_owned(),
g_value: self.text_in(source, f[1]).to_owned(),
} }
fn project_g_UBNFAST_2e_TokenDecl(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_TokenDecl { let f = &self.slots[node.a as usize..node.a as usize + 2]; super::g_UBNFAST_2e_TokenDecl { span: span_of(node), node_id: node.node_id as usize,
g_name: self.text_in(source, f[0]).to_owned(),
g_value: Box::new(self.project(source, f[1])),
} }
fn project_g_UBNFAST_2e_DeclarativeTokenValue(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_DeclarativeTokenValue { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_DeclarativeTokenValue { span: span_of(node), node_id: node.node_id as usize,
g_source: Box::new(self.project(source, f[0])),
} }
fn project_g_UBNFAST_2e_LexicalChoice(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_LexicalChoice { let f = &self.slots[node.a as usize..node.a as usize + 2]; super::g_UBNFAST_2e_LexicalChoice { span: span_of(node), node_id: node.node_id as usize,
g_alternatives: self.list_at(f[0], f[1]).iter().map(|&v| self.project(source, v)).collect(),
} }
fn project_g_UBNFAST_2e_LexicalSequence(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_LexicalSequence { let f = &self.slots[node.a as usize..node.a as usize + 2]; super::g_UBNFAST_2e_LexicalSequence { span: span_of(node), node_id: node.node_id as usize,
g_elements: self.list_at(f[0], f[1]).iter().map(|&v| self.project(source, v)).collect(),
} }
fn project_g_UBNFAST_2e_LexicalElement(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_LexicalElement { let f = &self.slots[node.a as usize..node.a as usize + 3]; super::g_UBNFAST_2e_LexicalElement { span: span_of(node), node_id: node.node_id as usize,
g_atom: Box::new(self.project(source, f[0])),
g_postfix: { let v = f[1]; (v != NONE).then(|| self.text_in(source, v).to_owned()) },
g_bounds: { let v = f[2]; (v != NONE).then(|| Box::new(self.project(source, v))) },
} }
fn project_g_UBNFAST_2e_LexicalLiteral(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_LexicalLiteral { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_LexicalLiteral { span: span_of(node), node_id: node.node_id as usize,
g_value: self.text_in(source, f[0]).to_owned(),
} }
fn project_g_UBNFAST_2e_LexicalGroup(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_LexicalGroup { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_LexicalGroup { span: span_of(node), node_id: node.node_id as usize,
g_body: Box::new(self.project(source, f[0])),
} }
fn project_g_UBNFAST_2e_LexicalOptional(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_LexicalOptional { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_LexicalOptional { span: span_of(node), node_id: node.node_id as usize,
g_body: Box::new(self.project(source, f[0])),
} }
fn project_g_UBNFAST_2e_LexicalRepeat(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_LexicalRepeat { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_LexicalRepeat { span: span_of(node), node_id: node.node_id as usize,
g_body: Box::new(self.project(source, f[0])),
} }
fn project_g_UBNFAST_2e_LexicalLookahead(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_LexicalLookahead { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_LexicalLookahead { span: span_of(node), node_id: node.node_id as usize,
g_body: Box::new(self.project(source, f[0])),
} }
fn project_g_UBNFAST_2e_LexicalNegativeLookahead(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_LexicalNegativeLookahead { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_LexicalNegativeLookahead { span: span_of(node), node_id: node.node_id as usize,
g_body: Box::new(self.project(source, f[0])),
} }
fn project_g_UBNFAST_2e_LexicalCapture(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_LexicalCapture { let f = &self.slots[node.a as usize..node.a as usize + 2]; super::g_UBNFAST_2e_LexicalCapture { span: span_of(node), node_id: node.node_id as usize,
g_name: self.text_in(source, f[0]).to_owned(),
g_body: Box::new(self.project(source, f[1])),
} }
fn project_g_UBNFAST_2e_LexicalSameAs(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_LexicalSameAs { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_LexicalSameAs { span: span_of(node), node_id: node.node_id as usize,
g_name: self.text_in(source, f[0]).to_owned(),
} }
fn project_g_UBNFAST_2e_LexicalRange(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_LexicalRange { let f = &self.slots[node.a as usize..node.a as usize + 2]; super::g_UBNFAST_2e_LexicalRange { span: span_of(node), node_id: node.node_id as usize,
g_min: self.text_in(source, f[0]).to_owned(),
g_max: self.text_in(source, f[1]).to_owned(),
} }
fn project_g_UBNFAST_2e_LexicalNegation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_LexicalNegation { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_LexicalNegation { span: span_of(node), node_id: node.node_id as usize,
g_chars: self.text_in(source, f[0]).to_owned(),
} }
fn project_g_UBNFAST_2e_LexicalXidIdentifier(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_LexicalXidIdentifier { let _ = source; super::g_UBNFAST_2e_LexicalXidIdentifier { span: span_of(node), node_id: node.node_id as usize,
} }
fn project_g_UBNFAST_2e_LexicalReference(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_LexicalReference { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_LexicalReference { span: span_of(node), node_id: node.node_id as usize,
g_name: Box::new(self.project(source, f[0])),
} }
fn project_g_UBNFAST_2e_UntilExpression(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_UntilExpression { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_UntilExpression { span: span_of(node), node_id: node.node_id as usize,
g_terminator: self.text_in(source, f[0]).to_owned(),
} }
fn project_g_UBNFAST_2e_NegationExpression(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_NegationExpression { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_NegationExpression { span: span_of(node), node_id: node.node_id as usize,
g_chars: self.text_in(source, f[0]).to_owned(),
} }
fn project_g_UBNFAST_2e_LookaheadExpression(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_LookaheadExpression { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_LookaheadExpression { span: span_of(node), node_id: node.node_id as usize,
g_pattern: self.text_in(source, f[0]).to_owned(),
} }
fn project_g_UBNFAST_2e_NegativeLookaheadExpression(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_NegativeLookaheadExpression { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_NegativeLookaheadExpression { span: span_of(node), node_id: node.node_id as usize,
g_pattern: self.text_in(source, f[0]).to_owned(),
} }
fn project_g_UBNFAST_2e_CharRangeExpression(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_CharRangeExpression { let f = &self.slots[node.a as usize..node.a as usize + 2]; super::g_UBNFAST_2e_CharRangeExpression { span: span_of(node), node_id: node.node_id as usize,
g_min: self.text_in(source, f[0]).to_owned(),
g_max: self.text_in(source, f[1]).to_owned(),
} }
fn project_g_UBNFAST_2e_CIExpression(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_CIExpression { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_CIExpression { span: span_of(node), node_id: node.node_id as usize,
g_word: self.text_in(source, f[0]).to_owned(),
} }
fn project_g_UBNFAST_2e_AdapterExpression(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_AdapterExpression { let f = &self.slots[node.a as usize..node.a as usize + 2]; super::g_UBNFAST_2e_AdapterExpression { span: span_of(node), node_id: node.node_id as usize,
g_id: self.text_in(source, f[0]).to_owned(),
g_version: self.text_in(source, f[1]).to_owned(),
} }
fn project_g_UBNFAST_2e_AnyExpression(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_AnyExpression { let _ = source; super::g_UBNFAST_2e_AnyExpression { span: span_of(node), node_id: node.node_id as usize,
} }
fn project_g_UBNFAST_2e_EofExpression(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_EofExpression { let _ = source; super::g_UBNFAST_2e_EofExpression { span: span_of(node), node_id: node.node_id as usize,
} }
fn project_g_UBNFAST_2e_EmptyExpression(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_EmptyExpression { let _ = source; super::g_UBNFAST_2e_EmptyExpression { span: span_of(node), node_id: node.node_id as usize,
} }
fn project_g_UBNFAST_2e_RuleDecl(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_RuleDecl { let f = &self.slots[node.a as usize..node.a as usize + 4]; super::g_UBNFAST_2e_RuleDecl { span: span_of(node), node_id: node.node_id as usize,
g_annotations: self.list_at(f[0], f[1]).iter().map(|&v| self.project(source, v)).collect(),
g_name: self.text_in(source, f[2]).to_owned(),
g_body: Box::new(self.project(source, f[3])),
} }
fn project_g_UBNFAST_2e_RootAnnotation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_RootAnnotation { let _ = source; super::g_UBNFAST_2e_RootAnnotation { span: span_of(node), node_id: node.node_id as usize,
} }
fn project_g_UBNFAST_2e_MappingAnnotation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_MappingAnnotation { let f = &self.slots[node.a as usize..node.a as usize + 3]; super::g_UBNFAST_2e_MappingAnnotation { span: span_of(node), node_id: node.node_id as usize,
g_className: Box::new(self.project(source, f[0])),
g_paramNames: self.list_at(f[1], f[2]).iter().map(|&v| self.text_in(source, v).to_owned()).collect(),
} }
fn project_g_UBNFAST_2e_EvalAnnotation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_EvalAnnotation { let f = &self.slots[node.a as usize..node.a as usize + 3]; super::g_UBNFAST_2e_EvalAnnotation { span: span_of(node), node_id: node.node_id as usize,
g_kind: self.text_in(source, f[0]).to_owned(),
g_params: self.list_at(f[1], f[2]).iter().map(|&v| self.project(source, v)).collect(),
} }
fn project_g_UBNFAST_2e_EvalParam(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_EvalParam { let f = &self.slots[node.a as usize..node.a as usize + 2]; super::g_UBNFAST_2e_EvalParam { span: span_of(node), node_id: node.node_id as usize,
g_key: self.text_in(source, f[0]).to_owned(),
g_value: self.text_in(source, f[1]).to_owned(),
} }
fn project_g_UBNFAST_2e_WhitespaceAnnotation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_WhitespaceAnnotation { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_WhitespaceAnnotation { span: span_of(node), node_id: node.node_id as usize,
g_style: { let v = f[0]; (v != NONE).then(|| self.text_in(source, v).to_owned()) },
} }
fn project_g_UBNFAST_2e_LexicalContextAnnotation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_LexicalContextAnnotation { let f = &self.slots[node.a as usize..node.a as usize + 4]; super::g_UBNFAST_2e_LexicalContextAnnotation { span: span_of(node), node_id: node.node_id as usize,
g_tokens: self.list_at(f[0], f[1]).iter().map(|&v| self.text_in(source, v).to_owned()).collect(),
g_literals: self.list_at(f[2], f[3]).iter().map(|&v| self.text_in(source, v).to_owned()).collect(),
} }
fn project_g_UBNFAST_2e_InterleaveAnnotation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_InterleaveAnnotation { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_InterleaveAnnotation { span: span_of(node), node_id: node.node_id as usize,
g_profile: self.text_in(source, f[0]).to_owned(),
} }
fn project_g_UBNFAST_2e_BackrefAnnotation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_BackrefAnnotation { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_BackrefAnnotation { span: span_of(node), node_id: node.node_id as usize,
g_name: self.text_in(source, f[0]).to_owned(),
} }
fn project_g_UBNFAST_2e_ScopeTreeAnnotation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_ScopeTreeAnnotation { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_ScopeTreeAnnotation { span: span_of(node), node_id: node.node_id as usize,
g_mode: self.text_in(source, f[0]).to_owned(),
} }
fn project_g_UBNFAST_2e_DeclaresAnnotation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_DeclaresAnnotation { let f = &self.slots[node.a as usize..node.a as usize + 2]; super::g_UBNFAST_2e_DeclaresAnnotation { span: span_of(node), node_id: node.node_id as usize,
g_symbol: self.text_in(source, f[0]).to_owned(),
g_description: { let v = f[1]; (v != NONE).then(|| self.text_in(source, v).to_owned()) },
} }
fn project_g_UBNFAST_2e_CatalogAnnotation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_CatalogAnnotation { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_CatalogAnnotation { span: span_of(node), node_id: node.node_id as usize,
g_context: self.text_in(source, f[0]).to_owned(),
} }
fn project_g_UBNFAST_2e_LeftAssocAnnotation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_LeftAssocAnnotation { let _ = source; super::g_UBNFAST_2e_LeftAssocAnnotation { span: span_of(node), node_id: node.node_id as usize,
} }
fn project_g_UBNFAST_2e_RightAssocAnnotation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_RightAssocAnnotation { let _ = source; super::g_UBNFAST_2e_RightAssocAnnotation { span: span_of(node), node_id: node.node_id as usize,
} }
fn project_g_UBNFAST_2e_LongestChoiceAnnotation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_LongestChoiceAnnotation { let _ = source; super::g_UBNFAST_2e_LongestChoiceAnnotation { span: span_of(node), node_id: node.node_id as usize,
} }
fn project_g_UBNFAST_2e_UniqueLongestChoiceAnnotation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_UniqueLongestChoiceAnnotation { let _ = source; super::g_UBNFAST_2e_UniqueLongestChoiceAnnotation { span: span_of(node), node_id: node.node_id as usize,
} }
fn project_g_UBNFAST_2e_NamePredicateAnnotation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_NamePredicateAnnotation { let f = &self.slots[node.a as usize..node.a as usize + 4]; super::g_UBNFAST_2e_NamePredicateAnnotation { span: span_of(node), node_id: node.node_id as usize,
g_snapshot: self.text_in(source, f[0]).to_owned(),
g_version: self.text_in(source, f[1]).to_owned(),
g_name: self.text_in(source, f[2]).to_owned(),
g_kind: self.text_in(source, f[3]).to_owned(),
} }
fn project_g_UBNFAST_2e_PredicateAnnotation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_PredicateAnnotation { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_PredicateAnnotation { span: span_of(node), node_id: node.node_id as usize,
g_name: self.text_in(source, f[0]).to_owned(),
} }
fn project_g_UBNFAST_2e_PredictiveChoiceAnnotation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_PredictiveChoiceAnnotation { let _ = source; super::g_UBNFAST_2e_PredictiveChoiceAnnotation { span: span_of(node), node_id: node.node_id as usize,
} }
fn project_g_UBNFAST_2e_PrecedenceAnnotation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_PrecedenceAnnotation { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_PrecedenceAnnotation { span: span_of(node), node_id: node.node_id as usize,
g_level: self.text_in(source, f[0]).to_owned(),
} }
fn project_g_UBNFAST_2e_DocAnnotation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_DocAnnotation { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_DocAnnotation { span: span_of(node), node_id: node.node_id as usize,
g_text: self.text_in(source, f[0]).to_owned(),
} }
fn project_g_UBNFAST_2e_RecoveryAnnotation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_RecoveryAnnotation { let f = &self.slots[node.a as usize..node.a as usize + 2]; super::g_UBNFAST_2e_RecoveryAnnotation { span: span_of(node), node_id: node.node_id as usize,
g_mode: { let v = f[0]; (v != NONE).then(|| self.text_in(source, v).to_owned()) },
g_syncTokens: { let v = f[1]; (v != NONE).then(|| self.text_in(source, v).to_owned()) },
} }
fn project_g_UBNFAST_2e_SkipAnnotation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_SkipAnnotation { let _ = source; super::g_UBNFAST_2e_SkipAnnotation { span: span_of(node), node_id: node.node_id as usize,
} }
fn project_g_UBNFAST_2e_CommonFieldAnnotation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_CommonFieldAnnotation { let f = &self.slots[node.a as usize..node.a as usize + 2]; super::g_UBNFAST_2e_CommonFieldAnnotation { span: span_of(node), node_id: node.node_id as usize,
g_fieldNames: self.list_at(f[0], f[1]).iter().map(|&v| self.text_in(source, v).to_owned()).collect(),
} }
fn project_g_UBNFAST_2e_EnumAnnotation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_EnumAnnotation { let _ = source; super::g_UBNFAST_2e_EnumAnnotation { span: span_of(node), node_id: node.node_id as usize,
} }
fn project_g_UBNFAST_2e_SimpleAnnotation(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_SimpleAnnotation { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_SimpleAnnotation { span: span_of(node), node_id: node.node_id as usize,
g_name: self.text_in(source, f[0]).to_owned(),
} }
fn project_g_UBNFAST_2e_ChoiceBody(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_ChoiceBody { let f = &self.slots[node.a as usize..node.a as usize + 2]; super::g_UBNFAST_2e_ChoiceBody { span: span_of(node), node_id: node.node_id as usize,
g_alternatives: self.list_at(f[0], f[1]).iter().map(|&v| self.project(source, v)).collect(),
} }
fn project_g_UBNFAST_2e_SequenceBody(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_SequenceBody { let f = &self.slots[node.a as usize..node.a as usize + 2]; super::g_UBNFAST_2e_SequenceBody { span: span_of(node), node_id: node.node_id as usize,
g_elements: self.list_at(f[0], f[1]).iter().map(|&v| self.project(source, v)).collect(),
} }
fn project_g_UBNFAST_2e_AnnotatedElement(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_AnnotatedElement { let f = &self.slots[node.a as usize..node.a as usize + 6]; super::g_UBNFAST_2e_AnnotatedElement { span: span_of(node), node_id: node.node_id as usize,
g_element: Box::new(self.project(source, f[0])),
g_postfix: { let v = f[1]; (v != NONE).then(|| self.text_in(source, v).to_owned()) },
g_bounds: { let v = f[2]; (v != NONE).then(|| Box::new(self.project(source, v))) },
g_separator: { let v = f[3]; (v != NONE).then(|| Box::new(self.project(source, v))) },
g_captureName: { let v = f[4]; (v != NONE).then(|| self.text_in(source, v).to_owned()) },
g_typeofConstraint: { let v = f[5]; (v != NONE).then(|| Box::new(self.project(source, v))) },
} }
fn project_g_UBNFAST_2e_BoundedQuantifier(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_BoundedQuantifier { let f = &self.slots[node.a as usize..node.a as usize + 3]; super::g_UBNFAST_2e_BoundedQuantifier { span: span_of(node), node_id: node.node_id as usize,
g_min: self.text_in(source, f[0]).to_owned(),
g_open: { let v = f[1]; (v != NONE).then(|| self.text_in(source, v).to_owned()) },
g_max: { let v = f[2]; (v != NONE).then(|| self.text_in(source, v).to_owned()) },
} }
fn project_g_UBNFAST_2e_OwnedCaptureElement(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_OwnedCaptureElement { let f = &self.slots[node.a as usize..node.a as usize + 2]; super::g_UBNFAST_2e_OwnedCaptureElement { span: span_of(node), node_id: node.node_id as usize,
g_name: self.text_in(source, f[0]).to_owned(),
g_body: Box::new(self.project(source, f[1])),
} }
fn project_g_UBNFAST_2e_ReplayElement(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_ReplayElement { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_ReplayElement { span: span_of(node), node_id: node.node_id as usize,
g_name: self.text_in(source, f[0]).to_owned(),
} }
fn project_g_UBNFAST_2e_CaptureScopeElement(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_CaptureScopeElement { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_CaptureScopeElement { span: span_of(node), node_id: node.node_id as usize,
g_body: Box::new(self.project(source, f[0])),
} }
fn project_g_UBNFAST_2e_CommitElement(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_CommitElement { let f = &self.slots[node.a as usize..node.a as usize + 2]; super::g_UBNFAST_2e_CommitElement { span: span_of(node), node_id: node.node_id as usize,
g_body: Box::new(self.project(source, f[0])),
g_message: { let v = f[1]; (v != NONE).then(|| self.text_in(source, v).to_owned()) },
} }
fn project_g_UBNFAST_2e_LabelElement(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_LabelElement { let f = &self.slots[node.a as usize..node.a as usize + 2]; super::g_UBNFAST_2e_LabelElement { span: span_of(node), node_id: node.node_id as usize,
g_label: self.text_in(source, f[0]).to_owned(),
g_body: Box::new(self.project(source, f[1])),
} }
fn project_g_UBNFAST_2e_CatchElement(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_CatchElement { let f = &self.slots[node.a as usize..node.a as usize + 4]; super::g_UBNFAST_2e_CatchElement { span: span_of(node), node_id: node.node_id as usize,
g_body: Box::new(self.project(source, f[0])),
g_alternative: Box::new(self.project(source, f[1])),
g_labels: self.list_at(f[2], f[3]).iter().map(|&v| self.text_in(source, v).to_owned()).collect(),
} }
fn project_g_UBNFAST_2e_GroupElement(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_GroupElement { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_GroupElement { span: span_of(node), node_id: node.node_id as usize,
g_body: Box::new(self.project(source, f[0])),
} }
fn project_g_UBNFAST_2e_OptionalElement(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_OptionalElement { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_OptionalElement { span: span_of(node), node_id: node.node_id as usize,
g_body: Box::new(self.project(source, f[0])),
} }
fn project_g_UBNFAST_2e_RepeatElement(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_RepeatElement { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_RepeatElement { span: span_of(node), node_id: node.node_id as usize,
g_body: Box::new(self.project(source, f[0])),
} }
fn project_g_UBNFAST_2e_ErrorElement(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_ErrorElement { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_ErrorElement { span: span_of(node), node_id: node.node_id as usize,
g_message: self.text_in(source, f[0]).to_owned(),
} }
fn project_g_UBNFAST_2e_TerminalElement(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_TerminalElement { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_TerminalElement { span: span_of(node), node_id: node.node_id as usize,
g_value: self.text_in(source, f[0]).to_owned(),
} }
fn project_g_UBNFAST_2e_RuleRefElement(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_RuleRefElement { let f = &self.slots[node.a as usize..node.a as usize + 3]; super::g_UBNFAST_2e_RuleRefElement { span: span_of(node), node_id: node.node_id as usize,
g_namespace: self.list_at(f[0], f[1]).iter().map(|&v| self.text_in(source, v).to_owned()).collect(),
g_name: self.text_in(source, f[2]).to_owned(),
} }
fn project_g_UBNFAST_2e_TypeofElement(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_TypeofElement { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_UBNFAST_2e_TypeofElement { span: span_of(node), node_id: node.node_id as usize,
g_captureName: self.text_in(source, f[0]).to_owned(),
} }
fn project_g_UBNFAST_2e_DottedIdentifier(&self, source: &str, node: &TreeNode) -> super::g_UBNFAST_2e_DottedIdentifier { let f = &self.slots[node.a as usize..node.a as usize + 2]; super::g_UBNFAST_2e_DottedIdentifier { span: span_of(node), node_id: node.node_id as usize,
g_parts: self.list_at(f[0], f[1]).iter().map(|&v| self.text_in(source, v).to_owned()).collect(),
} }
}
impl AstTree {
#[doc(hidden)] pub fn collect_value_spans(&self, source: &str, id: u32, path: &mut String, out: &mut Vec<ValueSpan>) { let _ = &source; let node = self.nodes[id as usize]; match node.kind { KIND_TEXT => out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: Some(self.text_in(source, id).to_owned()) }), KIND_NULL => {},
K_g_UBNFAST_2e_UBNFFile => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/grammars"); for (i, &v) in self.items(id, 0).iter().enumerate() { let len = path.len(); let _ = std::fmt::Write::write_fmt(path, format_args!("/{i}")); self.collect_value_spans(source, v, path, out); path.truncate(len); } path.truncate(len); }
},
K_g_UBNFAST_2e_ImportDecl => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/alias"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/path"); self.text_value_span(source, self.slot(id, 1), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_GrammarDecl => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/name"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/imports"); for (i, &v) in self.items(id, 1).iter().enumerate() { let len = path.len(); let _ = std::fmt::Write::write_fmt(path, format_args!("/{i}")); self.collect_value_spans(source, v, path, out); path.truncate(len); } path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/settings"); for (i, &v) in self.items(id, 3).iter().enumerate() { let len = path.len(); let _ = std::fmt::Write::write_fmt(path, format_args!("/{i}")); self.collect_value_spans(source, v, path, out); path.truncate(len); } path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/tokens"); for (i, &v) in self.items(id, 5).iter().enumerate() { let len = path.len(); let _ = std::fmt::Write::write_fmt(path, format_args!("/{i}")); self.collect_value_spans(source, v, path, out); path.truncate(len); } path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/rules"); for (i, &v) in self.items(id, 7).iter().enumerate() { let len = path.len(); let _ = std::fmt::Write::write_fmt(path, format_args!("/{i}")); self.collect_value_spans(source, v, path, out); path.truncate(len); } path.truncate(len); }
},
K_g_UBNFAST_2e_GlobalSetting => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/key"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/value"); self.collect_value_spans(source, self.slot(id, 1), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_StringSettingValue => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/value"); self.collect_value_spans(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_BlockSettingValue => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/entries"); for (i, &v) in self.items(id, 0).iter().enumerate() { let len = path.len(); let _ = std::fmt::Write::write_fmt(path, format_args!("/{i}")); self.collect_value_spans(source, v, path, out); path.truncate(len); } path.truncate(len); }
},
K_g_UBNFAST_2e_KeyValuePair => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/key"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/value"); self.text_value_span(source, self.slot(id, 1), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_TokenDecl => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/name"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/value"); self.collect_value_spans(source, self.slot(id, 1), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_DeclarativeTokenValue => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/source"); self.collect_value_spans(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_LexicalChoice => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/alternatives"); for (i, &v) in self.items(id, 0).iter().enumerate() { let len = path.len(); let _ = std::fmt::Write::write_fmt(path, format_args!("/{i}")); self.collect_value_spans(source, v, path, out); path.truncate(len); } path.truncate(len); }
},
K_g_UBNFAST_2e_LexicalSequence => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/elements"); for (i, &v) in self.items(id, 0).iter().enumerate() { let len = path.len(); let _ = std::fmt::Write::write_fmt(path, format_args!("/{i}")); self.collect_value_spans(source, v, path, out); path.truncate(len); } path.truncate(len); }
},
K_g_UBNFAST_2e_LexicalElement => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/atom"); self.collect_value_spans(source, self.slot(id, 0), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/postfix"); let v = self.slot(id, 1); if v != NONE { self.text_value_span(source, v, path, out); } path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/bounds"); let v = self.slot(id, 2); if v != NONE { self.collect_value_spans(source, v, path, out); } path.truncate(len); }
},
K_g_UBNFAST_2e_LexicalLiteral => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/value"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_LexicalGroup => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/body"); self.collect_value_spans(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_LexicalOptional => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/body"); self.collect_value_spans(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_LexicalRepeat => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/body"); self.collect_value_spans(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_LexicalLookahead => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/body"); self.collect_value_spans(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_LexicalNegativeLookahead => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/body"); self.collect_value_spans(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_LexicalCapture => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/name"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/body"); self.collect_value_spans(source, self.slot(id, 1), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_LexicalSameAs => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/name"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_LexicalRange => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/min"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/max"); self.text_value_span(source, self.slot(id, 1), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_LexicalNegation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/chars"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_LexicalXidIdentifier => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
},
K_g_UBNFAST_2e_LexicalReference => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/name"); self.collect_value_spans(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_UntilExpression => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/terminator"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_NegationExpression => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/chars"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_LookaheadExpression => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/pattern"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_NegativeLookaheadExpression => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/pattern"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_CharRangeExpression => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/min"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/max"); self.text_value_span(source, self.slot(id, 1), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_CIExpression => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/word"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_AdapterExpression => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/id"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/version"); self.text_value_span(source, self.slot(id, 1), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_AnyExpression => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
},
K_g_UBNFAST_2e_EofExpression => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
},
K_g_UBNFAST_2e_EmptyExpression => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
},
K_g_UBNFAST_2e_RuleDecl => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/annotations"); for (i, &v) in self.items(id, 0).iter().enumerate() { let len = path.len(); let _ = std::fmt::Write::write_fmt(path, format_args!("/{i}")); self.collect_value_spans(source, v, path, out); path.truncate(len); } path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/name"); self.text_value_span(source, self.slot(id, 2), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/body"); self.collect_value_spans(source, self.slot(id, 3), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_RootAnnotation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
},
K_g_UBNFAST_2e_MappingAnnotation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/className"); self.collect_value_spans(source, self.slot(id, 0), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/paramNames"); for (i, &v) in self.items(id, 1).iter().enumerate() { let len = path.len(); let _ = std::fmt::Write::write_fmt(path, format_args!("/{i}")); self.text_value_span(source, v, path, out); path.truncate(len); } path.truncate(len); }
},
K_g_UBNFAST_2e_EvalAnnotation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/kind"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/params"); for (i, &v) in self.items(id, 1).iter().enumerate() { let len = path.len(); let _ = std::fmt::Write::write_fmt(path, format_args!("/{i}")); self.collect_value_spans(source, v, path, out); path.truncate(len); } path.truncate(len); }
},
K_g_UBNFAST_2e_EvalParam => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/key"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/value"); self.text_value_span(source, self.slot(id, 1), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_WhitespaceAnnotation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/style"); let v = self.slot(id, 0); if v != NONE { self.text_value_span(source, v, path, out); } path.truncate(len); }
},
K_g_UBNFAST_2e_LexicalContextAnnotation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/tokens"); for (i, &v) in self.items(id, 0).iter().enumerate() { let len = path.len(); let _ = std::fmt::Write::write_fmt(path, format_args!("/{i}")); self.text_value_span(source, v, path, out); path.truncate(len); } path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/literals"); for (i, &v) in self.items(id, 2).iter().enumerate() { let len = path.len(); let _ = std::fmt::Write::write_fmt(path, format_args!("/{i}")); self.text_value_span(source, v, path, out); path.truncate(len); } path.truncate(len); }
},
K_g_UBNFAST_2e_InterleaveAnnotation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/profile"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_BackrefAnnotation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/name"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_ScopeTreeAnnotation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/mode"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_DeclaresAnnotation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/symbol"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/description"); let v = self.slot(id, 1); if v != NONE { self.text_value_span(source, v, path, out); } path.truncate(len); }
},
K_g_UBNFAST_2e_CatalogAnnotation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/context"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_LeftAssocAnnotation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
},
K_g_UBNFAST_2e_RightAssocAnnotation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
},
K_g_UBNFAST_2e_LongestChoiceAnnotation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
},
K_g_UBNFAST_2e_UniqueLongestChoiceAnnotation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
},
K_g_UBNFAST_2e_NamePredicateAnnotation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/snapshot"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/version"); self.text_value_span(source, self.slot(id, 1), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/name"); self.text_value_span(source, self.slot(id, 2), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/kind"); self.text_value_span(source, self.slot(id, 3), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_PredicateAnnotation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/name"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_PredictiveChoiceAnnotation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
},
K_g_UBNFAST_2e_PrecedenceAnnotation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/level"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_DocAnnotation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/text"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_RecoveryAnnotation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/mode"); let v = self.slot(id, 0); if v != NONE { self.text_value_span(source, v, path, out); } path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/syncTokens"); let v = self.slot(id, 1); if v != NONE { self.text_value_span(source, v, path, out); } path.truncate(len); }
},
K_g_UBNFAST_2e_SkipAnnotation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
},
K_g_UBNFAST_2e_CommonFieldAnnotation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/fieldNames"); for (i, &v) in self.items(id, 0).iter().enumerate() { let len = path.len(); let _ = std::fmt::Write::write_fmt(path, format_args!("/{i}")); self.text_value_span(source, v, path, out); path.truncate(len); } path.truncate(len); }
},
K_g_UBNFAST_2e_EnumAnnotation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
},
K_g_UBNFAST_2e_SimpleAnnotation => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/name"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_ChoiceBody => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/alternatives"); for (i, &v) in self.items(id, 0).iter().enumerate() { let len = path.len(); let _ = std::fmt::Write::write_fmt(path, format_args!("/{i}")); self.collect_value_spans(source, v, path, out); path.truncate(len); } path.truncate(len); }
},
K_g_UBNFAST_2e_SequenceBody => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/elements"); for (i, &v) in self.items(id, 0).iter().enumerate() { let len = path.len(); let _ = std::fmt::Write::write_fmt(path, format_args!("/{i}")); self.collect_value_spans(source, v, path, out); path.truncate(len); } path.truncate(len); }
},
K_g_UBNFAST_2e_AnnotatedElement => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/element"); self.collect_value_spans(source, self.slot(id, 0), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/postfix"); let v = self.slot(id, 1); if v != NONE { self.text_value_span(source, v, path, out); } path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/bounds"); let v = self.slot(id, 2); if v != NONE { self.collect_value_spans(source, v, path, out); } path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/separator"); let v = self.slot(id, 3); if v != NONE { self.collect_value_spans(source, v, path, out); } path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/captureName"); let v = self.slot(id, 4); if v != NONE { self.text_value_span(source, v, path, out); } path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/typeofConstraint"); let v = self.slot(id, 5); if v != NONE { self.collect_value_spans(source, v, path, out); } path.truncate(len); }
},
K_g_UBNFAST_2e_BoundedQuantifier => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/min"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/open"); let v = self.slot(id, 1); if v != NONE { self.text_value_span(source, v, path, out); } path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/max"); let v = self.slot(id, 2); if v != NONE { self.text_value_span(source, v, path, out); } path.truncate(len); }
},
K_g_UBNFAST_2e_OwnedCaptureElement => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/name"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/body"); self.collect_value_spans(source, self.slot(id, 1), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_ReplayElement => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/name"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_CaptureScopeElement => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/body"); self.collect_value_spans(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_CommitElement => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/body"); self.collect_value_spans(source, self.slot(id, 0), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/message"); let v = self.slot(id, 1); if v != NONE { self.text_value_span(source, v, path, out); } path.truncate(len); }
},
K_g_UBNFAST_2e_LabelElement => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/label"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/body"); self.collect_value_spans(source, self.slot(id, 1), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_CatchElement => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/body"); self.collect_value_spans(source, self.slot(id, 0), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/alternative"); self.collect_value_spans(source, self.slot(id, 1), path, out); path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/labels"); for (i, &v) in self.items(id, 2).iter().enumerate() { let len = path.len(); let _ = std::fmt::Write::write_fmt(path, format_args!("/{i}")); self.text_value_span(source, v, path, out); path.truncate(len); } path.truncate(len); }
},
K_g_UBNFAST_2e_GroupElement => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/body"); self.collect_value_spans(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_OptionalElement => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/body"); self.collect_value_spans(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_RepeatElement => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/body"); self.collect_value_spans(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_ErrorElement => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/message"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_TerminalElement => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/value"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_RuleRefElement => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/namespace"); for (i, &v) in self.items(id, 0).iter().enumerate() { let len = path.len(); let _ = std::fmt::Write::write_fmt(path, format_args!("/{i}")); self.text_value_span(source, v, path, out); path.truncate(len); } path.truncate(len); }
{ let len = path.len(); path.push_str("/fields/name"); self.text_value_span(source, self.slot(id, 2), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_TypeofElement => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/captureName"); self.text_value_span(source, self.slot(id, 0), path, out); path.truncate(len); }
},
K_g_UBNFAST_2e_DottedIdentifier => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/parts"); for (i, &v) in self.items(id, 0).iter().enumerate() { let len = path.len(); let _ = std::fmt::Write::write_fmt(path, format_args!("/{i}")); self.text_value_span(source, v, path, out); path.truncate(len); } path.truncate(len); }
},
_ => unreachable!("unknown AST node kind"), } }
}
#[cfg(feature="json")] impl AstTree {
/// 根の canonical JSON（所有 `Ast::canonical_json` と byte 一致）。
pub fn canonical_json(&self) -> Option<String> { self.root().map(|root| serde_json::to_string(&root.canonical_value()).expect("finite canonical AST")) }
}
#[cfg(feature="json")] impl<'t> NodeRef<'t> {
pub fn canonical_value(&self) -> serde_json::Value { let (tree, id) = (self.tree, self.id); let node = tree.nodes[id as usize]; let text = |v: u32| tree.text_in(&tree.source, v); let value = |v: u32| NodeRef { tree, id: v }.canonical_value(); let _ = (&text, &value); match node.kind { KIND_TEXT => serde_json::Value::String(text(id).to_owned()), KIND_NULL => serde_json::Value::Null,
K_g_UBNFAST_2e_UBNFFile => serde_json::json!({"fields":{
"grammars":(tree.items(id, 0).iter().map(|&v| value(v)).collect::<Vec<_>>()),
},"span":span_of(&node),"type":"UBNFFile"}),
K_g_UBNFAST_2e_ImportDecl => serde_json::json!({"fields":{
"alias":(text(tree.slot(id, 0))),
"path":(text(tree.slot(id, 1))),
},"span":span_of(&node),"type":"ImportDecl"}),
K_g_UBNFAST_2e_GrammarDecl => serde_json::json!({"fields":{
"imports":(tree.items(id, 1).iter().map(|&v| value(v)).collect::<Vec<_>>()),
"name":(text(tree.slot(id, 0))),
"rules":(tree.items(id, 7).iter().map(|&v| value(v)).collect::<Vec<_>>()),
"settings":(tree.items(id, 3).iter().map(|&v| value(v)).collect::<Vec<_>>()),
"tokens":(tree.items(id, 5).iter().map(|&v| value(v)).collect::<Vec<_>>()),
},"span":span_of(&node),"type":"GrammarDecl"}),
K_g_UBNFAST_2e_GlobalSetting => serde_json::json!({"fields":{
"key":(text(tree.slot(id, 0))),
"value":(value(tree.slot(id, 1))),
},"span":span_of(&node),"type":"GlobalSetting"}),
K_g_UBNFAST_2e_StringSettingValue => serde_json::json!({"fields":{
"value":(value(tree.slot(id, 0))),
},"span":span_of(&node),"type":"StringSettingValue"}),
K_g_UBNFAST_2e_BlockSettingValue => serde_json::json!({"fields":{
"entries":(tree.items(id, 0).iter().map(|&v| value(v)).collect::<Vec<_>>()),
},"span":span_of(&node),"type":"BlockSettingValue"}),
K_g_UBNFAST_2e_KeyValuePair => serde_json::json!({"fields":{
"key":(text(tree.slot(id, 0))),
"value":(text(tree.slot(id, 1))),
},"span":span_of(&node),"type":"KeyValuePair"}),
K_g_UBNFAST_2e_TokenDecl => serde_json::json!({"fields":{
"name":(text(tree.slot(id, 0))),
"value":(value(tree.slot(id, 1))),
},"span":span_of(&node),"type":"TokenDecl"}),
K_g_UBNFAST_2e_DeclarativeTokenValue => serde_json::json!({"fields":{
"source":(value(tree.slot(id, 0))),
},"span":span_of(&node),"type":"DeclarativeTokenValue"}),
K_g_UBNFAST_2e_LexicalChoice => serde_json::json!({"fields":{
"alternatives":(tree.items(id, 0).iter().map(|&v| value(v)).collect::<Vec<_>>()),
},"span":span_of(&node),"type":"LexicalChoice"}),
K_g_UBNFAST_2e_LexicalSequence => serde_json::json!({"fields":{
"elements":(tree.items(id, 0).iter().map(|&v| value(v)).collect::<Vec<_>>()),
},"span":span_of(&node),"type":"LexicalSequence"}),
K_g_UBNFAST_2e_LexicalElement => serde_json::json!({"fields":{
"atom":(value(tree.slot(id, 0))),
"bounds":({ let v = tree.slot(id, 2); (v != NONE).then(|| value(v)) }),
"postfix":({ let v = tree.slot(id, 1); (v != NONE).then(|| text(v)) }),
},"span":span_of(&node),"type":"LexicalElement"}),
K_g_UBNFAST_2e_LexicalLiteral => serde_json::json!({"fields":{
"value":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"LexicalLiteral"}),
K_g_UBNFAST_2e_LexicalGroup => serde_json::json!({"fields":{
"body":(value(tree.slot(id, 0))),
},"span":span_of(&node),"type":"LexicalGroup"}),
K_g_UBNFAST_2e_LexicalOptional => serde_json::json!({"fields":{
"body":(value(tree.slot(id, 0))),
},"span":span_of(&node),"type":"LexicalOptional"}),
K_g_UBNFAST_2e_LexicalRepeat => serde_json::json!({"fields":{
"body":(value(tree.slot(id, 0))),
},"span":span_of(&node),"type":"LexicalRepeat"}),
K_g_UBNFAST_2e_LexicalLookahead => serde_json::json!({"fields":{
"body":(value(tree.slot(id, 0))),
},"span":span_of(&node),"type":"LexicalLookahead"}),
K_g_UBNFAST_2e_LexicalNegativeLookahead => serde_json::json!({"fields":{
"body":(value(tree.slot(id, 0))),
},"span":span_of(&node),"type":"LexicalNegativeLookahead"}),
K_g_UBNFAST_2e_LexicalCapture => serde_json::json!({"fields":{
"body":(value(tree.slot(id, 1))),
"name":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"LexicalCapture"}),
K_g_UBNFAST_2e_LexicalSameAs => serde_json::json!({"fields":{
"name":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"LexicalSameAs"}),
K_g_UBNFAST_2e_LexicalRange => serde_json::json!({"fields":{
"max":(text(tree.slot(id, 1))),
"min":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"LexicalRange"}),
K_g_UBNFAST_2e_LexicalNegation => serde_json::json!({"fields":{
"chars":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"LexicalNegation"}),
K_g_UBNFAST_2e_LexicalXidIdentifier => serde_json::json!({"fields":{
},"span":span_of(&node),"type":"LexicalXidIdentifier"}),
K_g_UBNFAST_2e_LexicalReference => serde_json::json!({"fields":{
"name":(value(tree.slot(id, 0))),
},"span":span_of(&node),"type":"LexicalReference"}),
K_g_UBNFAST_2e_UntilExpression => serde_json::json!({"fields":{
"terminator":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"UntilExpression"}),
K_g_UBNFAST_2e_NegationExpression => serde_json::json!({"fields":{
"chars":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"NegationExpression"}),
K_g_UBNFAST_2e_LookaheadExpression => serde_json::json!({"fields":{
"pattern":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"LookaheadExpression"}),
K_g_UBNFAST_2e_NegativeLookaheadExpression => serde_json::json!({"fields":{
"pattern":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"NegativeLookaheadExpression"}),
K_g_UBNFAST_2e_CharRangeExpression => serde_json::json!({"fields":{
"max":(text(tree.slot(id, 1))),
"min":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"CharRangeExpression"}),
K_g_UBNFAST_2e_CIExpression => serde_json::json!({"fields":{
"word":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"CIExpression"}),
K_g_UBNFAST_2e_AdapterExpression => serde_json::json!({"fields":{
"id":(text(tree.slot(id, 0))),
"version":(text(tree.slot(id, 1))),
},"span":span_of(&node),"type":"AdapterExpression"}),
K_g_UBNFAST_2e_AnyExpression => serde_json::json!({"fields":{
},"span":span_of(&node),"type":"AnyExpression"}),
K_g_UBNFAST_2e_EofExpression => serde_json::json!({"fields":{
},"span":span_of(&node),"type":"EofExpression"}),
K_g_UBNFAST_2e_EmptyExpression => serde_json::json!({"fields":{
},"span":span_of(&node),"type":"EmptyExpression"}),
K_g_UBNFAST_2e_RuleDecl => serde_json::json!({"fields":{
"annotations":(tree.items(id, 0).iter().map(|&v| value(v)).collect::<Vec<_>>()),
"body":(value(tree.slot(id, 3))),
"name":(text(tree.slot(id, 2))),
},"span":span_of(&node),"type":"RuleDecl"}),
K_g_UBNFAST_2e_RootAnnotation => serde_json::json!({"fields":{
},"span":span_of(&node),"type":"RootAnnotation"}),
K_g_UBNFAST_2e_MappingAnnotation => serde_json::json!({"fields":{
"className":(value(tree.slot(id, 0))),
"paramNames":(tree.items(id, 1).iter().map(|&v| text(v)).collect::<Vec<_>>()),
},"span":span_of(&node),"type":"MappingAnnotation"}),
K_g_UBNFAST_2e_EvalAnnotation => serde_json::json!({"fields":{
"kind":(text(tree.slot(id, 0))),
"params":(tree.items(id, 1).iter().map(|&v| value(v)).collect::<Vec<_>>()),
},"span":span_of(&node),"type":"EvalAnnotation"}),
K_g_UBNFAST_2e_EvalParam => serde_json::json!({"fields":{
"key":(text(tree.slot(id, 0))),
"value":(text(tree.slot(id, 1))),
},"span":span_of(&node),"type":"EvalParam"}),
K_g_UBNFAST_2e_WhitespaceAnnotation => serde_json::json!({"fields":{
"style":({ let v = tree.slot(id, 0); (v != NONE).then(|| text(v)) }),
},"span":span_of(&node),"type":"WhitespaceAnnotation"}),
K_g_UBNFAST_2e_LexicalContextAnnotation => serde_json::json!({"fields":{
"literals":(tree.items(id, 2).iter().map(|&v| text(v)).collect::<Vec<_>>()),
"tokens":(tree.items(id, 0).iter().map(|&v| text(v)).collect::<Vec<_>>()),
},"span":span_of(&node),"type":"LexicalContextAnnotation"}),
K_g_UBNFAST_2e_InterleaveAnnotation => serde_json::json!({"fields":{
"profile":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"InterleaveAnnotation"}),
K_g_UBNFAST_2e_BackrefAnnotation => serde_json::json!({"fields":{
"name":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"BackrefAnnotation"}),
K_g_UBNFAST_2e_ScopeTreeAnnotation => serde_json::json!({"fields":{
"mode":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"ScopeTreeAnnotation"}),
K_g_UBNFAST_2e_DeclaresAnnotation => serde_json::json!({"fields":{
"description":({ let v = tree.slot(id, 1); (v != NONE).then(|| text(v)) }),
"symbol":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"DeclaresAnnotation"}),
K_g_UBNFAST_2e_CatalogAnnotation => serde_json::json!({"fields":{
"context":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"CatalogAnnotation"}),
K_g_UBNFAST_2e_LeftAssocAnnotation => serde_json::json!({"fields":{
},"span":span_of(&node),"type":"LeftAssocAnnotation"}),
K_g_UBNFAST_2e_RightAssocAnnotation => serde_json::json!({"fields":{
},"span":span_of(&node),"type":"RightAssocAnnotation"}),
K_g_UBNFAST_2e_LongestChoiceAnnotation => serde_json::json!({"fields":{
},"span":span_of(&node),"type":"LongestChoiceAnnotation"}),
K_g_UBNFAST_2e_UniqueLongestChoiceAnnotation => serde_json::json!({"fields":{
},"span":span_of(&node),"type":"UniqueLongestChoiceAnnotation"}),
K_g_UBNFAST_2e_NamePredicateAnnotation => serde_json::json!({"fields":{
"kind":(text(tree.slot(id, 3))),
"name":(text(tree.slot(id, 2))),
"snapshot":(text(tree.slot(id, 0))),
"version":(text(tree.slot(id, 1))),
},"span":span_of(&node),"type":"NamePredicateAnnotation"}),
K_g_UBNFAST_2e_PredicateAnnotation => serde_json::json!({"fields":{
"name":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"PredicateAnnotation"}),
K_g_UBNFAST_2e_PredictiveChoiceAnnotation => serde_json::json!({"fields":{
},"span":span_of(&node),"type":"PredictiveChoiceAnnotation"}),
K_g_UBNFAST_2e_PrecedenceAnnotation => serde_json::json!({"fields":{
"level":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"PrecedenceAnnotation"}),
K_g_UBNFAST_2e_DocAnnotation => serde_json::json!({"fields":{
"text":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"DocAnnotation"}),
K_g_UBNFAST_2e_RecoveryAnnotation => serde_json::json!({"fields":{
"mode":({ let v = tree.slot(id, 0); (v != NONE).then(|| text(v)) }),
"syncTokens":({ let v = tree.slot(id, 1); (v != NONE).then(|| text(v)) }),
},"span":span_of(&node),"type":"RecoveryAnnotation"}),
K_g_UBNFAST_2e_SkipAnnotation => serde_json::json!({"fields":{
},"span":span_of(&node),"type":"SkipAnnotation"}),
K_g_UBNFAST_2e_CommonFieldAnnotation => serde_json::json!({"fields":{
"fieldNames":(tree.items(id, 0).iter().map(|&v| text(v)).collect::<Vec<_>>()),
},"span":span_of(&node),"type":"CommonFieldAnnotation"}),
K_g_UBNFAST_2e_EnumAnnotation => serde_json::json!({"fields":{
},"span":span_of(&node),"type":"EnumAnnotation"}),
K_g_UBNFAST_2e_SimpleAnnotation => serde_json::json!({"fields":{
"name":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"SimpleAnnotation"}),
K_g_UBNFAST_2e_ChoiceBody => serde_json::json!({"fields":{
"alternatives":(tree.items(id, 0).iter().map(|&v| value(v)).collect::<Vec<_>>()),
},"span":span_of(&node),"type":"ChoiceBody"}),
K_g_UBNFAST_2e_SequenceBody => serde_json::json!({"fields":{
"elements":(tree.items(id, 0).iter().map(|&v| value(v)).collect::<Vec<_>>()),
},"span":span_of(&node),"type":"SequenceBody"}),
K_g_UBNFAST_2e_AnnotatedElement => serde_json::json!({"fields":{
"bounds":({ let v = tree.slot(id, 2); (v != NONE).then(|| value(v)) }),
"captureName":({ let v = tree.slot(id, 4); (v != NONE).then(|| text(v)) }),
"element":(value(tree.slot(id, 0))),
"postfix":({ let v = tree.slot(id, 1); (v != NONE).then(|| text(v)) }),
"separator":({ let v = tree.slot(id, 3); (v != NONE).then(|| value(v)) }),
"typeofConstraint":({ let v = tree.slot(id, 5); (v != NONE).then(|| value(v)) }),
},"span":span_of(&node),"type":"AnnotatedElement"}),
K_g_UBNFAST_2e_BoundedQuantifier => serde_json::json!({"fields":{
"max":({ let v = tree.slot(id, 2); (v != NONE).then(|| text(v)) }),
"min":(text(tree.slot(id, 0))),
"open":({ let v = tree.slot(id, 1); (v != NONE).then(|| text(v)) }),
},"span":span_of(&node),"type":"BoundedQuantifier"}),
K_g_UBNFAST_2e_OwnedCaptureElement => serde_json::json!({"fields":{
"body":(value(tree.slot(id, 1))),
"name":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"OwnedCaptureElement"}),
K_g_UBNFAST_2e_ReplayElement => serde_json::json!({"fields":{
"name":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"ReplayElement"}),
K_g_UBNFAST_2e_CaptureScopeElement => serde_json::json!({"fields":{
"body":(value(tree.slot(id, 0))),
},"span":span_of(&node),"type":"CaptureScopeElement"}),
K_g_UBNFAST_2e_CommitElement => serde_json::json!({"fields":{
"body":(value(tree.slot(id, 0))),
"message":({ let v = tree.slot(id, 1); (v != NONE).then(|| text(v)) }),
},"span":span_of(&node),"type":"CommitElement"}),
K_g_UBNFAST_2e_LabelElement => serde_json::json!({"fields":{
"body":(value(tree.slot(id, 1))),
"label":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"LabelElement"}),
K_g_UBNFAST_2e_CatchElement => serde_json::json!({"fields":{
"alternative":(value(tree.slot(id, 1))),
"body":(value(tree.slot(id, 0))),
"labels":(tree.items(id, 2).iter().map(|&v| text(v)).collect::<Vec<_>>()),
},"span":span_of(&node),"type":"CatchElement"}),
K_g_UBNFAST_2e_GroupElement => serde_json::json!({"fields":{
"body":(value(tree.slot(id, 0))),
},"span":span_of(&node),"type":"GroupElement"}),
K_g_UBNFAST_2e_OptionalElement => serde_json::json!({"fields":{
"body":(value(tree.slot(id, 0))),
},"span":span_of(&node),"type":"OptionalElement"}),
K_g_UBNFAST_2e_RepeatElement => serde_json::json!({"fields":{
"body":(value(tree.slot(id, 0))),
},"span":span_of(&node),"type":"RepeatElement"}),
K_g_UBNFAST_2e_ErrorElement => serde_json::json!({"fields":{
"message":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"ErrorElement"}),
K_g_UBNFAST_2e_TerminalElement => serde_json::json!({"fields":{
"value":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"TerminalElement"}),
K_g_UBNFAST_2e_RuleRefElement => serde_json::json!({"fields":{
"name":(text(tree.slot(id, 2))),
"namespace":(tree.items(id, 0).iter().map(|&v| text(v)).collect::<Vec<_>>()),
},"span":span_of(&node),"type":"RuleRefElement"}),
K_g_UBNFAST_2e_TypeofElement => serde_json::json!({"fields":{
"captureName":(text(tree.slot(id, 0))),
},"span":span_of(&node),"type":"TypeofElement"}),
K_g_UBNFAST_2e_DottedIdentifier => serde_json::json!({"fields":{
"parts":(tree.items(id, 0).iter().map(|&v| text(v)).collect::<Vec<_>>()),
},"span":span_of(&node),"type":"DottedIdentifier"}),
_ => unreachable!("unknown AST node kind"), } }
}
}
