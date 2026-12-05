# Java / Rust 生成物の機能差（#93 段階 1）

調査基準は master の `916d602dcab1bb239ea83fda7bc4a408cb8f4e9a`。生成器の入口、生成テンプレート、P4 の例、既存の fixture と CI の実行対象を照合した。表はこの時点の実装を示す。規模は後続の実装・fixture・CI 変更を含む概算（S は 1〜2 人日、M は 3〜5 人日）。各記号は [親 issue #93][parent] の 1 PR 分の作業単位に対応する。検証済みの既存契約は fixture や golden を根拠にし、この棚卸しで新たな Java/Rust の実行差分は採取していない。

## パーサと実行時 API

| 機能 | Java | Rust | 根拠のファイル | 差を埋める案 | 規模 |
|---|---|---|---|---|---|
| 認識、カーソル、公開位置 | prefix / 全入力、consumed / matched、内部 UTF-16、公開 code point | 同じ解析区分とカーソル、内部 UTF-8 byte、公開 code point | [JavaEmitter.java][je]、[emit.rs][re]、[D 表][design] D-007 / D-013 / D-024 | 共有契約を維持。内部座標は各言語の表現を維持する | — |
| 正規表現・大小文字無視 | DFA に加え、IR で許可された `Pattern` フォールバック。大小文字判定は Java の文字 API | DFA が必要。大小文字無視は Java の simple case mapping の近似で Unicode 版差が残る | [Validation.java][jval]、[JavaEmitter.java][je]、[validate.rs][rval]、[input.rs][ri] | A1 でフォールバックの明示的な対象外を D 表に記録し、共通 DFA の最長 prefix・空一致・補助面を固定。A2 で Unicode 差の再現 fixture と共有契約を定義 | A1 S / A2 M |
| 左再帰・優先順位 | front が脱糖した規則と tier 関数。正規化を検証し、`leftRecursionRewrite` を要求する IR を受け付ける。間接左再帰・climbing 計画は拒否 | 通常の脱糖済み規則は同様。`requiredFeatures` の `leftRecursionRewrite` は明示拒否。未脱糖の左再帰・climbing 計画も拒否 | [Validation.java][jval]、[validate.rs][rval]、[D 表][design] D-004 / D-010 / D-016 / D-039 | A16 で同じ脱糖済み IR の処理を揃えるか、契約から外す条件を D 表に記録 | A16 S |
| typed AST・mapping・評価器 | record / enum、node span、生成 evaluator。mapping 失敗は `MappingException` に構文結果を添える。evaluator に `DebugStrategy` | 所有 enum / struct、node span、生成 evaluator trait。mapping 失敗は結果の `DiagnosticKind::Mapping`。evaluator に共通の enter/exit フックなし | [JavaEmitter.java][je]、[MappingException.java][jmap]、[api.rs][ra]、[evaluator.rs][reval]、D-006 / D-028 / D-074 / D-078 | A3 で mapping の公開結果を比較し、既存 API の投影を明文化。A4 で evaluator の enter/exit フック順を揃える。数値 token の直接 capture は両方とも字句 | A3 S / A4 S |
| 診断・位置・再解析 | 主診断 record と `nativeFailure`。既存構築子・`DEFAULT` は診断あり、`RECOGNIZE` は診断なし。観測なしの構文失敗を再解析 | 診断列に kind / message（任意）/ length、別の hints。既定は診断なし。失敗・回復や診断が必要な結果を診断ありで再解析 | [ParseOptions.java][jo]、[Diagnostic.java][jd]、[JavaEmitter.java][je]、[api.rs][ra]、[finish.rs][rf]、[比較契約][diag] D-011 / D-014 / D-019 / D-020 / D-023 / D-026 / D-027 | A5 で主位置・最遠到達・候補・メッセージの共有部分を固定。内部 hints と既存 oracle の意図的な主位置差は D 表と fixture で明記。LSP の表示文は B2 で wire を照合 | A5 M |
| 回復 | IR の AUTO / SYNC / SKIP。回復位置・候補・同期文字列・飛ばした範囲・capture ID を公開 | 同じ回復規則。公開 `Recovery` は同期 span と capture ID、関連診断は別配列。同期文字列と飛ばした範囲を driver が復元 | [Session.java][js]、[ParseResult.java][jr]、[api.rs][ra]、[driver.rs][rd]、D-021 / D-025 / D-031 / D-069 | A5 で診断と回復の対応付け・同期文字の境界・補助面を同じ fixture で比較 | A5 |
| 出現表・位置付き値 | capture 出現と診断は互換構築子で既定オン、`withObservations` で落とせる。lexical は既定オフで、要求時は token 名付きの単一の rule/token 表。node span はオブジェクト同一性 | `occurrences` / `value_spans` / `lexical` は既定オフ。lexical rule と token が別表。value span は canonical AST pointer で指定できる | [ParseOptions.java][jo]、[ParseResult.java][jr]、[api.rs][ra]、[finish.rs][rf]、D-035 / D-056 / D-057 | A6 で公開出現の共通投影と観測なしの挙動を固定。A7 で同値の text が反復する場合も個々の value span を Java から取得できるようにする | A6 M / A7 M |
| scope・capture・context・静的 catalog | scope 宣言／参照・診断・効果・解決表。capture の context と出現を結合した catalog が結果に付く。driver に静的表 | scope 効果と宣言／参照・診断、capture の site ID と `metadata::CATALOGS` で context の結合が可能。driver は解析時 scope と静的 catalog を投影 | [ParseResult.java][jr]、[Session.java][js]、[api.rs][ra]、[metadata.rs][rm]、[両 driver の契約][wire] D-025 / D-029 | A6 で解決・rollback・context 別の出現を同じ fixture に投影する。LSP の外部 catalog 照合は B8 | A6 |
| Extern scanner | `ScanState` は UTF-16。driver 起動時にクラス／JAR を読み込み、scanner を選択。scanner 付きの入口は stack 増量再試行の対象外 | state は byte、mutable trait に scope 参照を渡す。driver は scanners feature で registry を組み込む。借用 scanner の入口も stack 増量再試行の対象外 | [TokenScanner.java][jscan]、[api.rs][ra]、[emit.rs][re]、[driver 契約][wire] D-008 / D-023 / D-070 | A8 で scanner の境界・再実行・scope 効果・未登録時の失敗を同じ fixture で検証し、ホスト固有の登録方法を D 表に記録 | A8 M |
| 資源上限・stack | `maxDepth` 既定 10,000、`Thread` での再試行 | `max_depth` 既定 10,000 に加え入力・arena・memo・診断・効果・mapping 等の個別予算。native thread 再試行と wasm32 上の保護 | [ParseOptions.java][jo]、[JavaEmitter.java][je]、[api.rs][ra]、[emit.rs][re]、D-070 / D-071 | A9 で共通の論理深さの観測を固定し、追加予算と stack 実装の扱いを D 表で決める | A9 M |

## 最適化、CLI と検証

| 機能 | Java | Rust | 根拠のファイル | 差を埋める案 | 規模 |
|---|---|---|---|---|---|
| LL(1) 認識表 | `withLl1(true)` で有効、既定オフ | `ll1: false` で比較経路、既定オン。AST・観測を要求した経路は表の対象外 | [Ll1.java][jl]、[Ll1EquivalenceTest.java][jlt]、[api.rs][ra]、[ll1.rs のテスト][rlt]、D-091 / D-105 | A10 で適用条件・失敗／上限時のフォールバック・driver の既定と明示値を横断テストし、既定値の統一可否を計測して決定 | A10 M |
| bulk scan / SWAR | bulk scan 既定オン、`-Dubnfc.scan=false` で比較。生成器 `--swar` のとき UTF-16 の ASCII lane を一括走査 | bulk scan 既定オン、`scan: false` で比較。生成器 cargo feature `swar` で UTF-8 の ASCII word と word 走査前の 2 byte の表引き。両方の既定は scalar | [Scanning.java][jsc]、[Main.java][jm]、[scan.rs][rsc]、[CI][ci]、D-072 / D-080 / D-100 / D-104 | A11 で scalar / SWAR の共通差分 fixture と設定入口を揃える。短い区間の表を Java で採用するかは計測し、効かなければ言語別の判断を D 表に記録 | A11 M |
| AST 高速経路・内部構造 | `ubnfc.directAst` 既定オン。capture event から直接 typed AST を作り、Recipe A/B に切替可能 | packed event → typed arena → 所有 AST、`ast_tree` で arena を返せる。Java の Recipe 切替に相当する経路なし | [Session.java][js]、[DirectAstEquivalenceTest.java][jat]、[api.rs][ra]、[tree.rs][rt]、D-006 / D-055 / D-068 / D-077 / D-079 / D-094 / D-107 | A12 で両言語の AST・span を比較し、arena の公開有無と内部表現を言語別に保つ理由を D 表に記録 | A12 M |
| その他の高速化と計数 | predict / exclusive / factor / plain match / capture bypass を内部スイッチ化。Java の factor は診断なしの経路。Rust の `Statistics` に対応する公開 API は無い | predict / factor / memo / buffer reuse は既定オン、lexical DFA cache は既定オフ。公開 `Statistics`、DIAG の単相化、memo hash 再利用 | [Session.java][js]、[api.rs][ra]、[runtime.rs][rr]、[Java P4][p4j]、[Rust P4][p4r]、[共通 runtime template][rbase]、D-036 / D-056〜D-059 / D-061 / D-066 / D-068 / D-075 / D-106 / D-107 | A13 でオン／オフの意味同値を固定し、許容する言語固有の最適化とカウンタを D 表に記録 | A13 M |
| 生成 CLI / driver の形式 | Java ソースと Java package（既定は IR 由来）、JDK 17 以上。driver は既定生成、stdin/stdout の JSON Lines | Cargo crate、または組み込み module。driver は既定生成、同じ JSON Lines。各言語内で依存ゼロ | [Java README][jread]、[Rust README][rread]、[Main.java][jm]、[Rust CLI][rc]、[driver 契約][wire] D-025 / D-076 / D-081 | A14 で起動・共通 wire・不正要求の扱いと互換性を固定。言語固有の成果物形式は D 表で明記 | A14 S |
| driver の追加出力・比較範囲 | `nativeFailure`、`mappingErrorKind` / `mappingMessage`。両方の driver が lexical や AST 位置の観測を持つ | `hints`、診断に `deepestRule` / `rulePath` / 回復 ID。差分 fuzz は lexical・内部診断を比較対象にせず、mappingError の有無を比較 | [Driver.java][jdr]、[driver.rs][rd]、[observe.rs][fz]、[比較契約][diag] | A3 / A5 / A6 / A7 の共有観測を A14 の差分テストに接続。非契約の metadata も wire 上の存在は文書化 | A14 |
| harness / fuzz / corpus | `ubnfc-harness` の Java runner、pinned Classic の oracle、生成 Java の LSP / DAP golden。fuzzer は Java と Rust を対で起動 | Rust runner と同じ corpus。Rust の主診断位置だけの oracle 投影あり。Rust に LSP / DAP の差分走行なし | [spec corpus][spec]、[oracle corpus][oracle]、[observe.rs][fz]、[CI][ci]、[Stage5GoldenTest.java][stage] D-011 / D-033 / D-082 / D-103 | パーサの既存比較は維持し、B1 / C1 からプロトコルの比較を別の fixture 群として native CI に追加 | B1 / C1 |
| wasm | JDK 17 の Java ソースを生成。wasm ビルドや呼出し ABI の CI なし | wasm32-unknown-unknown で JSON driver・P4 lib・self-host のビルド。wasm 側は stack 増量 thread なし。エディタ API の C ABI は #92 の提案 | [wasm 報告][wasm]、[emit.rs][re]、[CI][ci]、D-070 / D-081 | A15 で配布対象・wasm の stack 観測を契約化。共通入力を Java / native Rust で比較し、Rust wasm の CI を維持。#92 の ABI を Rust エディタ機能に利用 | A15 S |

## LSP とエディタ配布

Java は `ubnfc-lsp` の別入口から `--emit-lsp` で生成する（D-060）。生成サーバーが lsp4j を使い、生成パーサは標準ライブラリで動く。Rust の現行生成器にはサーバー、TextMate データ、VSIX 用サーバーの生成経路がない。Rust は #92 の transport 非依存 API を再利用し、std の入出力と既存の [driver の JSON 実装][rjson] を起点に小さな stdio JSON-RPC 層を設ける。生成したサーバーを実行して Java の応答と比べる。D-093 の増分再解析は設計段階で、初期対応は両方とも全文同期とする。

| 機能 | Java | Rust | 根拠のファイル | 差を埋める案 | 規模 |
|---|---|---|---|---|---|
| stdio と文書ライフサイクル | initialize / shutdown / exit、open/change/save/close、設定・監視ファイル更新、文書 version。失敗時は成功した前半を解析して索引化（D-062） | 生成経路なし | [LspEmitter.java][le]、[ServerMain.java][lsm]、[LanguageServerImpl.java][lsi]、[DocumentStore.java][lds]、[Analysis.java][la]、[Positions.java][lp]、[ParserUnchangedTest.java][lu] | B1 で opt-in 生成・Content-Length・要求 ID・全文同期・UTF-16 座標・プロトコル差分 runner を作る。段階ごとに実装済み capability だけを照合 | B1 M |
| diagnostics | syntax / trailing・scope・採用済み recovery。期待ラベルを日本語に整形し UTF-16 の range、code、severity、relatedInformation と data を発行 | パーサ診断はある。Java と同じ通知を生成する経路なし | [Diagnostics.java][ld]、[Analysis.java][la]、[UBNF golden][ug]、[stax LSP golden][sg] | B2 で #92 の観測と位置変換を使い、正常・不正・回復・診断のクリアを比較。A5 の言語別位置をそのまま wire 差にしない | B2 M |
| hover / completion | `@doc`、規則・記号・context を位置から引く。期待候補と可視シンボルで補完 | 生成サーバーなし。#92 に関数の計画 | [Hovers.java][lh]、[Completion.java][lco]、[Symbols.java][lsy]、[UBNF golden][ug] | B3 で #92 の API を包み、P4 と UBNF で候補・説明・順序・空結果を比較 | B3 M |
| definition / references / rename / document symbols | scope または lexical fallback の文書内索引。rename は綴り単位、構文不正などでは空編集。document symbols は同じ索引から投影 | 生成サーバーなし | [Symbols.java][lsy]、[LanguageServerImpl.java][lsi]、[stage5 golden][stg]、D-086 | B4 で A6 の scope と rule/token 観測を使い、宣言・参照・rename の編集範囲と文書シンボルを比較 | B4 M |
| folding / semantic tokens / inlay hints | scope と終端間コメントから folding。semantic tokens は full と legend。inlay は IR に該当の明示 capture がある場合だけ通知 | 生成サーバーなし。#92 に semantic tokens 関数の計画 | [FoldingRanges.java][lf]、[SemanticTokens.java][lst]、[LanguageServerImpl.java][lsi]、[stage5 golden][stg]、D-087 / D-108 | B5 で閉じた scope、偽コメント、補助面と CRLF、token の delta、範囲指定された inlay を比較 | B5 M |
| signature help / formatting | 言語側の provider / formatter 注入時だけ advertise。formatting は既存解析を使う編集で、構文不正などは空 | 生成サーバーなし | [SignatureHelpProvider.java][lsh]、[DocumentFormatter.java][ldf]、[stage5 golden][stg] | B6 で生成 trait と同じテスト言語の hook を用意し、capability、offset、active parameter、編集の内容と空結果を比較 | B6 M |
| code actions | `SyntaxQuickFix` 注入時だけ QuickFix。診断 ID、現在の文書、クライアントの versioned edit 対応を検証 | 生成サーバーなし | [CodeActions.java][lca]、[SyntaxQuickFix.java][lsf]、[stage5 golden][stg] | B7 で古い診断・未対応クライアント・正しい version・不正編集を比較 | B7 M |
| 文法意味検査・外部 catalog | UBNF の明示 `--validator` が既存 front の JSON CLI を呼ぶ。編集中の相対 import を解決。context を `.tecatalog` と照合し、設定変更で再診断 | 生成サーバーなし。静的 catalog は parser metadata にある | [FrontValidation.java][lv]、[CatalogDiagnostics.java][lc]、[validation golden][vg]、D-101 / D-102 | B8 で front の起動・import とエラーを移植、B9 で catalog の設定・照合・再読込を移植。各々に Java 比較 | B8 M / B9 M |
| TextMate と VS Code 例 | `TmLanguageEmitter`、P4 / UBNF / stax の拡張が生成 JAR を起動。VSIX 組み立ては既存ツール | Rust server を組み込んだ例なし | [TmLanguageEmitter.java][ltm]、[UBNF VS Code][uv]、[P4 VS Code][pv]、[stax VS Code][sv] | B10 で既存の TextMate データ生成・クライアントを再利用し、Rust 実行物の選択を追加。生成・起動・応答は新規 Node 依存を増やさず検査 | B10 M |

## DAP

Java は LSP と組み合わせて `--emit-dap` で生成する（D-067）。Rust は native の opt-in 実行物を生成し、LSP と JSON / Content-Length の処理を共有する。DAP の `seq`、`request_seq`、`command`、response / event は DAP 固有のメッセージとして実装する。

| 機能 | Java | Rust | 根拠のファイル | 差を埋める案 | 規模 |
|---|---|---|---|---|---|
| 生成・起動・AST 停止・基本ステップ | initialize / launch / configurationDone。AST を深さ優先に歩き、next / stepIn / stepOut / continue / pause / disconnect、停止・終了イベントを返す | typed AST と span。生成 adapter なし | [DapEmitter.java][de]、[DapMain.java][dm]、[Steps.java][ds]、[DebugAdapter.java][da]、[UBNF golden][ug] | C1 で AST と位置から同じ停止列を作り、差分 runner で前進・終了・capability を比較 | C1 M |
| breakpoint / breakpointLocations / hit condition | AST の停止位置へ解決し、登録ごとに正整数 hit 条件を計数。位置はクライアントの行列基点と UTF-16 を使用 | adapter なし | [DebugAdapter.java][da]、[stage5 golden][stg]、D-109 | C2 で候補範囲、登録、再 launch、hit 条件の妥当範囲、停止理由を比較 | C2 M |
| threads / stackTrace / scopes / variables / watch | 1 スレッド、AST の stack / fields、見えている scope。bridge 付きの REPL / 停止中の読み取り専用 watch。setExpression は拒否。setVariable は capability が false で、要求を直接受けた場合は bridge に委譲（既定は拒否） | adapter なし | [AstWalk.java][dw]、[DebugAdapter.java][da]、[EvaluatorBridge.java][db]、[評価器の例][ded]、[stage5 golden][stg]、D-088 / D-109 | C3 で型付きの Rust bridge と観測を生成。frame/handle の寿命、watch の状態保全、setExpression の拒否、setVariable の既定の拒否と bridge 応答を比較 | C3 M |
| 条件付き breakpoint / logpoint | 条件は対応 bridge が評価。平文 logpoint、対応 bridge で式展開。停止前に評価し output を発行 | adapter なし | [DebugAdapter.java][da]、[EvaluatorBridge.java][db]、[stage5 golden][stg] | C4 でヒット・条件・ログの評価順、式の拒否、停止せず継続する通知を比較 | C4 M |
| stepBack / reverseContinue | 既定無効。対応 bridge では停止履歴と evaluator snapshot、hit 数を復元。履歴なし・復元失敗はエラー | adapter なし | [DebugAdapter.java][da]、[EvaluatorBridge.java][db]、[dap-reverse.json][drev]。D-109 の当時の記述から #80 で進展 | C5 で bridge の原子的 restore と履歴を実装し、成功・失敗・状態保存・再発進を比較 | C5 M |

## 実装順と完了判定

- パーサ側では A3 / A5 / A6 / A7 で公開観測を先に固定する。各 PR は同じ文法・入力 fixture から両 backend を生成し、共有 wire / 投影を比較する。言語別を維持する場合は D 表に理由と例外を列挙し、共有部分の同値と例外の境界を自動化する。
- LSP は B1 から、#92 の API を使う B2 / B3 / B5 と索引の B4 に進む。拡張点の B6 / B7、外部診断の B8 / B9 を加え、B10 で既存のクライアントから起動を確認する。
- DAP は B1 の framing を再利用し、C1 から C2 / C3、次いで C4 / C5 に進む。段階 5 の fixture と P4 / UBNF の golden を出発点とし、stax の span・scope も使う。
- プロトコル比較では両方の生成実行物に同じ fixture と操作列を投入する。通知・イベントの順序、capability、成功／エラー、空配列と null / 欠落、範囲と表示文を比較する。起動ディレクトリ由来のパスや採番される相関 ID は参照関係を確かめた上で正規化する。差分 runner は既存の self-hosted native CI に載せる。既定のパーサ生成物の byte 一致と wasm ビルドも維持する。
## 子 issue と先行条件

| 報告書の作業単位 | 子 issue | 先行条件 |
|---|---|---|
| A14 | JSON Lines driver の共通契約を差分テストで固定する [#94](https://github.com/opaopa6969/ubnfc/issues/94) | なし |
| A1 | REGEX の DFA と Java Pattern の可搬範囲を固定する [#95](https://github.com/opaopa6969/ubnfc/issues/95) | [#94](https://github.com/opaopa6969/ubnfc/issues/94) |
| A2 | 大小文字を無視する照合の Unicode 契約を揃える [#96](https://github.com/opaopa6969/ubnfc/issues/96) | [#94](https://github.com/opaopa6969/ubnfc/issues/94) |
| A3 | mapping 失敗の公開観測を揃える [#97](https://github.com/opaopa6969/ubnfc/issues/97) | [#94](https://github.com/opaopa6969/ubnfc/issues/94) |
| A4 | 生成 evaluator の巡回フックを揃える [#98](https://github.com/opaopa6969/ubnfc/issues/98) | [#97](https://github.com/opaopa6969/ubnfc/issues/97) |
| A5 | 構文診断・回復と既定の観測契約を固定する [#99](https://github.com/opaopa6969/ubnfc/issues/99) | [#94](https://github.com/opaopa6969/ubnfc/issues/94) |
| A6 | scope・capture・context の公開投影を揃える [#100](https://github.com/opaopa6969/ubnfc/issues/100) | [#94](https://github.com/opaopa6969/ubnfc/issues/94) |
| A7 | mapped value の位置表を揃える [#101](https://github.com/opaopa6969/ubnfc/issues/101) | [#97](https://github.com/opaopa6969/ubnfc/issues/97)、[#100](https://github.com/opaopa6969/ubnfc/issues/100) |
| A8 | Extern scanner の観測と再試行の契約を固定する [#102](https://github.com/opaopa6969/ubnfc/issues/102) | [#99](https://github.com/opaopa6969/ubnfc/issues/99)、[#100](https://github.com/opaopa6969/ubnfc/issues/100) |
| A9 | 資源予算と論理深さの互換範囲を固定する [#103](https://github.com/opaopa6969/ubnfc/issues/103) | [#99](https://github.com/opaopa6969/ubnfc/issues/99) |
| A10 | LL(1) 認識表の既定値とフォールバックを照合する [#104](https://github.com/opaopa6969/ubnfc/issues/104) | [#99](https://github.com/opaopa6969/ubnfc/issues/99)、[#94](https://github.com/opaopa6969/ubnfc/issues/94) |
| A11 | scalar と SWAR を共通の境界 fixture で比較する [#105](https://github.com/opaopa6969/ubnfc/issues/105) | [#104](https://github.com/opaopa6969/ubnfc/issues/104) |
| A12 | Java 直接 AST と Rust arena の公開契約を照合する [#106](https://github.com/opaopa6969/ubnfc/issues/106) | [#97](https://github.com/opaopa6969/ubnfc/issues/97)、[#101](https://github.com/opaopa6969/ubnfc/issues/101) |
| A13 | predict・factor・cache の意味同値と計数範囲を固定する [#107](https://github.com/opaopa6969/ubnfc/issues/107) | [#99](https://github.com/opaopa6969/ubnfc/issues/99)、[#100](https://github.com/opaopa6969/ubnfc/issues/100) |
| A15 | 生成物の wasm 対応範囲を契約に記録する [#108](https://github.com/opaopa6969/ubnfc/issues/108) | [#103](https://github.com/opaopa6969/ubnfc/issues/103) |
| A16 | 左再帰正規化の IR 必須機能の扱いを揃える [#109](https://github.com/opaopa6969/ubnfc/issues/109) | [#94](https://github.com/opaopa6969/ubnfc/issues/94) |
| B1 | Rust 生成 LSP の stdio と差分テスト基盤を作る [#110](https://github.com/opaopa6969/ubnfc/issues/110) | なし |
| B2 | Rust 生成 LSP の診断通知を Java と揃える [#111](https://github.com/opaopa6969/ubnfc/issues/111) | [#110](https://github.com/opaopa6969/ubnfc/issues/110)、[#99](https://github.com/opaopa6969/ubnfc/issues/99)、[#92](https://github.com/opaopa6969/ubnfc/issues/92) |
| B3 | Rust 生成 LSP の hover と completion を揃える [#112](https://github.com/opaopa6969/ubnfc/issues/112) | [#110](https://github.com/opaopa6969/ubnfc/issues/110)、[#100](https://github.com/opaopa6969/ubnfc/issues/100)、[#92](https://github.com/opaopa6969/ubnfc/issues/92) |
| B4 | Rust 生成 LSP の文書内ナビゲーションを揃える [#113](https://github.com/opaopa6969/ubnfc/issues/113) | [#110](https://github.com/opaopa6969/ubnfc/issues/110)、[#100](https://github.com/opaopa6969/ubnfc/issues/100) |
| B5 | Rust 生成 LSP の folding・semantic tokens・inlay を揃える [#114](https://github.com/opaopa6969/ubnfc/issues/114) | [#113](https://github.com/opaopa6969/ubnfc/issues/113)、[#92](https://github.com/opaopa6969/ubnfc/issues/92) |
| B6 | Rust 生成 LSP の signature help と formatting の拡張点を揃える [#115](https://github.com/opaopa6969/ubnfc/issues/115) | [#110](https://github.com/opaopa6969/ubnfc/issues/110) |
| B7 | Rust 生成 LSP の構文 quick fix を揃える [#116](https://github.com/opaopa6969/ubnfc/issues/116) | [#111](https://github.com/opaopa6969/ubnfc/issues/111) |
| B8 | Rust 生成 UBNF LSP に front CLI の意味検査を付ける [#117](https://github.com/opaopa6969/ubnfc/issues/117) | [#111](https://github.com/opaopa6969/ubnfc/issues/111) |
| B9 | Rust 生成 LSP の外部 catalog 診断を揃える [#118](https://github.com/opaopa6969/ubnfc/issues/118) | [#111](https://github.com/opaopa6969/ubnfc/issues/111)、[#100](https://github.com/opaopa6969/ubnfc/issues/100) |
| C1 | Rust 生成 DAP の stdio と AST 前進操作を作る [#119](https://github.com/opaopa6969/ubnfc/issues/119) | [#110](https://github.com/opaopa6969/ubnfc/issues/110)、[#106](https://github.com/opaopa6969/ubnfc/issues/106) |
| C2 | Rust 生成 DAP の breakpoint・位置照会・hit 条件を揃える [#120](https://github.com/opaopa6969/ubnfc/issues/120) | [#119](https://github.com/opaopa6969/ubnfc/issues/119) |
| C3 | Rust 生成 DAP の stack・variables・watch を揃える [#121](https://github.com/opaopa6969/ubnfc/issues/121) | [#119](https://github.com/opaopa6969/ubnfc/issues/119)、[#100](https://github.com/opaopa6969/ubnfc/issues/100) |
| C4 | Rust 生成 DAP の条件付き breakpoint と logpoint を揃える [#122](https://github.com/opaopa6969/ubnfc/issues/122) | [#120](https://github.com/opaopa6969/ubnfc/issues/120)、[#121](https://github.com/opaopa6969/ubnfc/issues/121) |
| C5 | Rust 生成 DAP の stepBack と reverseContinue を揃える [#123](https://github.com/opaopa6969/ubnfc/issues/123) | [#120](https://github.com/opaopa6969/ubnfc/issues/120)、[#121](https://github.com/opaopa6969/ubnfc/issues/121) |
| B10 | Rust 生成 LSP / DAP を既存の VS Code 例から起動する [#124](https://github.com/opaopa6969/ubnfc/issues/124) | [#112](https://github.com/opaopa6969/ubnfc/issues/112)、[#113](https://github.com/opaopa6969/ubnfc/issues/113)、[#114](https://github.com/opaopa6969/ubnfc/issues/114)、[#115](https://github.com/opaopa6969/ubnfc/issues/115)、[#116](https://github.com/opaopa6969/ubnfc/issues/116)、[#117](https://github.com/opaopa6969/ubnfc/issues/117)、[#118](https://github.com/opaopa6969/ubnfc/issues/118)、[#122](https://github.com/opaopa6969/ubnfc/issues/122)、[#123](https://github.com/opaopa6969/ubnfc/issues/123) |

[parent]: https://github.com/opaopa6969/ubnfc/issues/93
[design]: ../design/03-design-v1.md
[diag]: ../design/04-cursor-and-diagnostics-contract.md
[wire]: ../harness-driver-protocol.md
[wasm]: 2026-09-24-wasm32-build.md
[ci]: ../../.github/workflows/ci.yml
[spec]: ../../corpus/spec/README.md
[oracle]: ../../corpus/oracle/README.md
[fz]: ../../crates/ubnfc-fuzz/src/observe.rs
[p4j]: ../../examples/p4-java/README.md
[p4r]: ../../examples/p4-rust/README.md
[jread]: ../../ubnfc-java/README.md
[rread]: ../../crates/ubnfc-rust/README.md
[je]: ../../ubnfc-java/src/main/java/org/unlaxer/ubnfc/java/emit/JavaEmitter.java
[jval]: ../../ubnfc-java/src/main/java/org/unlaxer/ubnfc/java/ir/Validation.java
[jl]: ../../ubnfc-java/src/main/java/org/unlaxer/ubnfc/java/emit/Ll1.java
[jsc]: ../../ubnfc-java/src/main/java/org/unlaxer/ubnfc/java/emit/Scanning.java
[jm]: ../../ubnfc-java/src/main/java/org/unlaxer/ubnfc/java/Main.java
[js]: ../../ubnfc-java/src/main/resources/templates/internal/Session.java
[jmap]: ../../ubnfc-java/src/main/resources/templates/api/MappingException.java
[jo]: ../../ubnfc-java/src/main/resources/templates/api/ParseOptions.java
[jr]: ../../ubnfc-java/src/main/resources/templates/api/ParseResult.java
[jd]: ../../ubnfc-java/src/main/resources/templates/api/Diagnostic.java
[jscan]: ../../ubnfc-java/src/main/resources/templates/api/TokenScanner.java
[jdr]: ../../ubnfc-java/src/main/resources/templates/driver/Driver.java
[jlt]: ../../ubnfc-java/src/test/java/org/unlaxer/ubnfc/java/Ll1EquivalenceTest.java
[jat]: ../../examples/p4-java/src/test/java/org/unlaxer/ubnfc/examples/p4/DirectAstEquivalenceTest.java
[re]: ../../crates/ubnfc-rust/src/emit.rs
[rval]: ../../crates/ubnfc-rust/src/validate.rs
[reval]: ../../crates/ubnfc-rust/src/evaluator.rs
[rm]: ../../crates/ubnfc-rust/src/metadata.rs
[rsc]: ../../crates/ubnfc-rust/src/scan.rs
[rc]: ../../crates/ubnfc-rust/src/bin/ubnfc-rust.rs
[ra]: ../../crates/ubnfc-rust/templates/api.rs
[ri]: ../../crates/ubnfc-rust/templates/input.rs
[rf]: ../../crates/ubnfc-rust/templates/finish.rs
[rd]: ../../crates/ubnfc-rust/templates/driver.rs
[rt]: ../../crates/ubnfc-rust/templates/tree.rs
[rr]: ../../crates/ubnfc-rust/templates/runtime.rs
[rbase]: ../../crates/ubnfc-rt-template/src/
[rjson]: ../../crates/ubnfc-rust/templates/driver_json.rs
[rlt]: ../../crates/ubnfc-rust/tests/ll1.rs
[le]: ../../ubnfc-lsp/src/main/java/org/unlaxer/ubnfc/lsp/LspEmitter.java
[de]: ../../ubnfc-lsp/src/main/java/org/unlaxer/ubnfc/lsp/DapEmitter.java
[ltm]: ../../ubnfc-lsp/src/main/java/org/unlaxer/ubnfc/lsp/TmLanguageEmitter.java
[lsm]: ../../ubnfc-lsp/src/main/resources/lsp-templates/ServerMain.java
[lsi]: ../../ubnfc-lsp/src/main/resources/lsp-templates/LanguageServerImpl.java
[lds]: ../../ubnfc-lsp/src/main/resources/lsp-templates/DocumentStore.java
[la]: ../../ubnfc-lsp/src/main/resources/lsp-templates/Analysis.java
[lp]: ../../ubnfc-lsp/src/main/resources/lsp-templates/Positions.java
[ld]: ../../ubnfc-lsp/src/main/resources/lsp-templates/Diagnostics.java
[lh]: ../../ubnfc-lsp/src/main/resources/lsp-templates/Hovers.java
[lco]: ../../ubnfc-lsp/src/main/resources/lsp-templates/Completion.java
[lsy]: ../../ubnfc-lsp/src/main/resources/lsp-templates/Symbols.java
[lf]: ../../ubnfc-lsp/src/main/resources/lsp-templates/FoldingRanges.java
[lst]: ../../ubnfc-lsp/src/main/resources/lsp-templates/SemanticTokens.java
[lsh]: ../../ubnfc-lsp/src/main/resources/lsp-templates/SignatureHelpProvider.java
[ldf]: ../../ubnfc-lsp/src/main/resources/lsp-templates/DocumentFormatter.java
[lca]: ../../ubnfc-lsp/src/main/resources/lsp-templates/CodeActions.java
[lsf]: ../../ubnfc-lsp/src/main/resources/lsp-templates/SyntaxQuickFix.java
[lv]: ../../ubnfc-lsp/src/main/resources/lsp-templates/FrontValidation.java
[lc]: ../../ubnfc-lsp/src/main/resources/lsp-templates/CatalogDiagnostics.java
[dm]: ../../ubnfc-lsp/src/main/resources/dap-templates/DapMain.java
[ds]: ../../ubnfc-lsp/src/main/resources/dap-templates/Steps.java
[da]: ../../ubnfc-lsp/src/main/resources/dap-templates/DebugAdapter.java
[dw]: ../../ubnfc-lsp/src/main/resources/dap-templates/AstWalk.java
[db]: ../../ubnfc-lsp/src/main/resources/dap-templates/EvaluatorBridge.java
[lu]: ../../ubnfc-lsp/src/test/java/org/unlaxer/ubnfc/lsp/ParserUnchangedTest.java
[stage]: ../../ubnfc-lsp/src/test/java/org/unlaxer/ubnfc/lsp/Stage5GoldenTest.java
[stg]: ../../ubnfc-lsp/src/test/resources/stage5/
[vg]: ../../ubnfc-lsp/src/test/resources/validation/
[drev]: ../../ubnfc-lsp/src/test/resources/stage5/dap-reverse.json
[ded]: ../../examples/stage5-debug/
[ug]: ../../examples/ubnf-vscode/server/src/test/resources/golden/
[sg]: ../../examples/stax/lsp/golden/
[uv]: ../../examples/ubnf-vscode/README.md
[pv]: ../../examples/p4-vscode/README.md
[sv]: ../../examples/stax/vscode/README.md

### B1 の実装（#110）

Rust は `--emit-lsp` で依存ゼロの stdio サーバーを追加生成する。
`fixtures/lsp/stdio.json` を cargo の生成バイナリ試験と Maven の `RustParityTest` が共有し、
Content-Length・要求 ID・全文同期・open/change/save/close・shutdown/exit と
BMP 外文字の診断位置を照合する。initialize は同期能力を比較し、他の能力は後続 B 作業で扱う。
数値 ID の実装差と明示的な境界期待値は D-111 に記録した。

B1 のローカル検証では `mvn -q -DskipTests package` と既存 LSP Maven 試験、
`cargo test --workspace --no-fail-fast` を実行した。作業用 `CARGO_TARGET_DIR` を
子 crate へ継承すると既存の 6 ターゲット（harness の runall/scanners/stax_boundaries、
Rust の classic_parameterized/driver/generated）が想定する生成バイナリ位置とずれるため、
トップレベルには `--target-dir`、子の一時生成先には banto 配下の `TMPDIR` を指定して
その 6 ターゲットを再試験し、すべて成功した。既存の Maven 意味検査も
`ubnfc.validation.command` に作業用 target の ubnfc を指定して成功した。

### B6 の実装（#115）

Rust の生成 LSP に `SignatureHelpProvider` と `DocumentFormatter` を注入できる。
能力通知は provider の有無に従い、署名の trigger・active parameter・範囲検証と
整形の再解析・終端列保存は Java と同じ契約にした。
共通 `fixtures/lsp/extensions.json` を Maven/cargo の実 stdio 試験で照合する。
注入なし、通常整形、トークン変更、構文破壊、構文不正の元文書、整形済み文書、
BMP 外文字と CRLF、閉じた文書を含む。B6 の通知比較は URI のみを投影し、
診断本文・座標は B1/A5 の試験で扱う。backend 固有として維持する新しい差はない。

B6 の検証: `cargo test -p ubnfc-rust --test lsp`、`mvn -q -DskipTests package`、
`mvn -q -Plsp -pl ubnfc-lsp -am test '-Dtest=org.unlaxer.ubnfc.lsp.*Test'`
（作業用 ubnfc は `ubnfc.validation.command` で指定）が成功。
生成オフ時の parser byte 一致と、従来の B1 stdio fixture も同じ実行で確認した。

## #92 の実装（2026-12-05）

`--emit-editor` を opt-in で追加。診断の CP / UTF-16 範囲、expected 由来の補完、Java と同じ5分類の semantic tokens、規則の `@doc` hover を std と既存 JSON のみで生成する。
意味診断・識別子補完・追加 hover の trait を公開し、Stax の実装例を試験する。
wasm の C ABI は alloc/request/free と UTF-8 JSON を使い、パーサの unsafe 禁止は維持した。
詳細は [API と ABI の契約](../rust-editor.md)。

#99 が導入した D-112 の AUTO / SYNC / SKIP fixture の入力と回復範囲を再利用する。
Java と Rust の共通 golden は `fixtures/editor/`。Stax で4関数、BMP 外文字、CRLF、複数行文字列、失敗時の正常前半を検証する。
Java LSP と診断位置・回復 skippedRange・semantic tokens・終端 hover・literal 補完が一致する。
syntax の一般的な位置差は D-014 / D-112 の既存契約を維持する（lookahead-failure の `a` は Java CP1 / Rust CP0）。

既存の scope 診断は公開 API から利用する。scope/capture/context による宣言の可視性や記号 hover は #112、
正常前半の scope 診断と通知の統合は #111、LSP semantic tokens の接続は #114 に残す。
#92 はそれらが再利用する関数と trait の土台であり、LSP の新しい method はここでは増やさない。

検証: `mvn -q -DskipTests package`、Maven LSP 全体、Rust editor/LSP の7試験、
生成 Stax の `clippy --lib -- -D warnings`、wasm32 の release ビルドと Node C ABI golden は成功。
`cargo test --workspace --no-fail-fast` は全対象を完走し、driver_parity の wire 契約1件だけが
作業ツリーに残った旧生成器の選択で失敗した。`UBNFC_RUST_GENERATOR` を今回の生成器へ指定し、
同 target の wire・診断/回復2試験を再実行して成功した。エディタ生成物の不変性と共通 golden は全体試験内でも成功。

#100（PR #130）のマージ後、最新 master を取り込んだ。D-113 の scope/capture/context 公開契約を含む状態で既存の scope 診断を利用する。可視性と catalog のエディタ投影は予定どおり #111/#112 の範囲に残す。

CRLF の途中で終わる終端の semantic tokens も Java の座標規則に揃え、`fixtures/editor/line-endings.json` を native・Java・wasm の共通境界試験に追加した。

CI の追加ランナーでは stable が新規自動導入された直後に wasm target がなく、先行 master run が準備段階で失敗した。wasm32 受け入れ試験を環境の事前状態に依存させないため、両ジョブで `rustup target add --toolchain stable wasm32-unknown-unknown` を明示する。

追加ランナーの native ジョブでも JDK が release 21 を扱えず、Java ビルド前提が満たされていなかった。`actions/setup-java` で JDK 21 を明示し、従来ランナーの事前インストールへの依存も取り除く。

## A8 完了: Extern scanner（#102）

同じ `extern` IR と JSON fixture を Maven / Cargo の自動テストから読み、UTF-16 /
UTF-8 の境界から公開 code point cursor、capture、内側の mapped text、scope 宣言、
最遠診断へ投影する結果を固定した。状態を持つ scanner の選択肢再試行、効果の rollback、
診断用再解析を memo オン／オフで検証する。登録漏れは Java の設定例外と Rust の
構文失敗を明示的に維持する。登録方法と stack 増量再試行の対象外である理由は
[観測と再試行の契約](../harness-driver-protocol.md#extern-scanner-の観測と再試行)に記録した。

#138 の CI run 47496842024 は scanner テストより前に、ランナーからの
`JAVA_TOOL_OPTIONS` の起動通知が stderr 契約に混入し、wasm ジョブでは共有 Cargo
出力先によって `./target/release/ubnfc` が存在しないため失敗した。workflow の shell
で JVM 注入オプションを除き、直接参照する CLI / wasm 成果物の出力先を明示する。
テストの stderr 検証や受け入れ条件を緩めず、ランナーの事前設定への依存を除く。
共有 `CARGO_TARGET_DIR` は生成 crate の `target/debug/driver` を使う既存 E2E にも
影響するため、CI の shell 全体で継承しない。直接参照する wasm 出力先の指定も維持する。

## A13 完了: 最適化の意味同値と計数（#107）

共通 `optimization` fixture で、Java の内部 5 スイッチと memo、Rust の predict /
factor / memo / lexical cache / buffer reuse の組合せを検証する。AST・出現・診断の
要求別に受理・cursor・診断・scope・canonical AST を固定し、Rust の memo / lexical
cache が実際に働くことと、factor によって実行回数だけが減ることも確かめる。
Statistics は返却 attempt 内の計数とし、Java への同名 API の追加は行わない。
判断と個々のフィールドの範囲は D-106 と [観測契約](../optimization-observations.md)に記録した。

## B2: Rust LSP の診断通知（#111）

`--emit-lsp` で #92 のエディタ診断を同梱し、解析済み結果を渡す API を共用する。
採用済み AUTO / SYNC / SKIP 回復は成功文書でも通知し、`data` の ruleId / mode /
expected / skippedRange と relatedInformation を Java と照合する。
全文失敗時は D-062 と同じく最遠位置以下の成功する最長前半を再解析し、
構文診断の prefix 情報と scope-prefix を付ける。元のパーサ観測は変更しない。

`fixtures/lsp/{diagnostics,line-diagnostics,recovery-auto,recovery-sync,recovery-skip}.json`
を Rust の `tests/lsp.rs` と Java の `RustParityTest` が実 stdio に流す。
補助面文字・CRLF の UTF-16 範囲、文面、code、severity、relatedInformation、data、
複数 scope 診断の順序、文書変更と close による診断クリアを比較する。
回復文法に空文字を与えた構文エラーの primary 候補だけは D-014 / D-027 / D-112 の
言語固有契約を維持し、fixture の `javaExpected` と `difference` に具体値を記録する。
それ以外の診断項目を投影・除外せず比較する。実機操作が必要な受け入れ条件はない。

## B7: Rust LSP の構文 quick fix（#116）

`Server::with_quick_fix` で言語側の `SyntaxQuickFix` を注入できる。
Java と同じく provider 指定時だけ能力を通知し、versioned edit 対応クライアントと
version のある文書だけを編集する。文書更新ごとのサーバー全体の revision を
`quickFixDiagnosticId` に使い、source/code/range/ID が現在の主構文診断に一致するときだけ
候補を検査する。挿入後の全文が回復なしで成功することを確認し、version 付き
`documentChanges` と現在の診断を返す。保存時は revision を変えず、再 open では更新する。

`fixtures/lsp/quickfix.json` を Java の `RustParityTest` と Rust の `tests/lsp.rs` が共用する。
同じセミコロン挿入 provider と無効候補 provider で、現在／過去・別文書・欠落／数値 ID、
同一 version の再通知、version 欠落、未対応クライアント、範囲・kind、補助面と CRLF、
空タイトル・空編集・修正後の構文不正、close/reopen を比較する。
診断の文面や severity は Java と同じく照合キーに含めないことも固定する。
主診断の候補表示だけは D-014 / D-027 / D-112 の既存差を `javaExpected` に明記する。
診断 ID、拒否条件、編集の内容と version には差がない。

## #113 文書内ナビゲーション

Rust の生成 LSP に definition / references / rename / documentSymbol を追加した。
Java と同じ scope event の再生と、scope 記号が無い文法の capture site / lexical fallback を使用する。
定義は参照時の scope で解決し、references と rename は文書内の綴り単位とする。
rename は全文の解析成功かつ空白だけではない新名に限り、重複位置を除いた昇順の編集を返す。
無効文書の索引は解析に成功する最長の前半から作る。

`fixtures/lsp/navigation-{scope,lexical}.json` を Maven の `RustParityTest` と
Cargo の `ubnfc-rust/tests/lsp.rs` が同じ stdio 要求・期待応答として使用する。
入れ子の同名宣言、宣言位置からの照会、宣言を含む参照、綴り単位の rename、
空・空白・null の新名、未読込・閉じた文書、無効文書、CRLF・補助面文字、能力通知を比較する。
scope fixture の IR は #100 の `fixtures/driver-parity/scope.ir.json` と同一である。
言語固有の応答差は設けていない。実機操作を必要とする受け入れ条件はない。

### B9（#118）外部 catalog 診断

Rust 生成 LSP も D-102 の `initializationOptions.catalogs` / `didChangeConfiguration.settings.catalogs` を解釈し、明示された `.tecatalog` の canonical v1 を照合する。capture site と静的 metadata を結合し、全文失敗時は D-062 の成功した前半だけを使う。context フィルタ、exact / prefixWithSuffix、UTF-16 接尾辞長、文書変更・保存・設定変更・監視通知での再読込を Java と揃えた。設定名の順序は補助面文字も含めて Java の UTF-16 順とする。

共通 `fixtures/lsp/catalog.json` の44往復を Rust / Java の stdio で実行する。未保存文書・CRLF・補助面文字・複数文書の通知順、無指定と設定解除、無効設定、未発見・不正 UTF-8・ディレクトリ・1 MiB 超過・不正行を検証する。catalog 診断は全フィールドを共通期待値で照合し、構文診断2件の既存差だけを D-014 / D-020 / D-027 / D-112 の明示期待値に残す。生成パーサと第三者依存は変更していない。

### B8（#117）意味検査

Rust の生成 UBNF LSP も D-101 の明示絶対パス `--validator` と front JSON CLI を利用する。未保存文書を一時領域に保存し、相対 import / pkg import を元文書基準で解決する。元文書・import 先は変更しない。10 秒・1 MiB の上限、起動失敗・不正 JSON・異常終了の明示診断、更新通知での再診断を Java と揃えた。

共通 `fixtures/lsp/validation.json` を `scripts/check-lsp-validation.py` で生成 Java / Rust の stdio に流す。Maven `RustParityTest` と Cargo `tests/lsp.rs` に組み込み、front の診断全体（先頭位置・Unicode 文面・配列順）を同じ期待値で照合する。主構文診断の既存差のみ D-014 / D-020 / D-027 / D-112 に従う明示期待値に残す。

### #114: Rust LSP の folding・semantic tokens・inlay

`--emit-lsp` に foldingRange、semanticTokens/full、inlayHint を追加した。
semantic tokens の分類と delta 化は #92 のエディタ API を再利用し、legend も同じ定数を参照する。
folding は scope と終端間の block comment、inlay は skip でない明示 tokenRef capture を対象とする。
`fixtures/lsp/presentation*.json` を Rust と Java の生成 stdio サーバーに流し、CRLF・補助面文字、
入れ子 scope、リテラル中の偽コメント、複数行 token、範囲端の inlay、正常前半、未読込・空入力・close 後の空結果と能力通知を比較する。
言語固有の差は追加していない。

### #112: Rust LSP の hover・completion

`--emit-lsp` に hover と completion を追加した。#92 の終端 hover・期待候補を再利用し、
#113 の索引から宣言・参照の説明と可視名を加える。scope の登録時刻、内側の同名宣言、
正常前半の部分索引、UTF-16 座標と補完順を Java と同じ規則で扱う。
共通エディタ関数も builtin parser の quoted literal（数値の `.` など）を候補に含め、
trivia の区切りを除外し、文法の keyword 表で候補種別を決める。

`fixtures/lsp/language-*.json` を両 backend の生成 stdio サーバーで比較する。
実際の UBNF/P4 IR、doc-demo、scope fixture により、`@doc`、宣言 description、宣言位置、
可視名・期待候補・並び順、終端の右端、CRLF・補助面文字、正常前半、未読込・該当なし・close 後を検証する。
UBNF/P4 の原文法には `@doc` がないため、その経路は既存 doc-demo を使う。
言語固有の差は追加していない。

### B10 / #124 の対応

P4 / UBNF / stax の既存拡張で `server.backend` を選べるようにし、Rust の生成実行物を
絶対パスで指定する。既存の TextMate・クライアント・VSIX 手段を再利用し、npm 依存は追加しない。
P4 / UBNF は LSP と DAP、stax は既存の LSP が対象。
[ビルド・設定・検査範囲](../vscode-rust-servers.md)に OS と配布範囲を記載した。
`fixtures/lsp/vscode-*.json` と `fixtures/dap/vscode-p4.json` を既存の Java / Rust 共通
fixture 検査へ追加し、CI で拡張の起動設定 smoke も実行する。
実機の拡張ホスト・画面操作は [#28](https://github.com/opaopa6969/ubnfc/issues/28) で確認する。
