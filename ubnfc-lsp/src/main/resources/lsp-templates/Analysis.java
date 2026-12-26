package __PACKAGE__;

import java.util.List;
import java.util.Map;
import __API_PACKAGE__.ParseOptions;
import __API_PACKAGE__.ParseResult;
import __API_PACKAGE__.TokenScanner;

/**
 * 1 文書ぶんの解析結果。増分解析は無いので、文書が変わるたびに丸ごと作り直す（D-060）。
 *
 * <p>2 つの解析を持つ。
 * <ul>
 *   <li><b>primary</b> — 全文を認識モード（D-023 の二段構え）で解析したもの。診断の出所。</li>
 *   <li><b>scoped</b> — scope 観測・lexical の出所。全文が通ればそれ自身。
 *       <b>失敗したときは、最遠失敗位置以下で単独で解析に成功する最長の前半を使う</b>。</li>
 * </ul>
 *
 * <p><b>なぜ切って解析し直すのか</b>（段階 2 の唯一のパリティ欠落、D-062）。
 * 生成パーサの {@code ScopeStore} は失敗した枝を巻き戻すので、入口規則が失敗した文書では
 * {@code declarations()} / {@code references()} / {@code diagnostics()} が<b>全部空</b>になる。
 * 巻き戻しをやめれば観測契約（{@code docs/design/04-cursor-and-diagnostics-contract.md} と
 * D-025 の scope 観測）が変わってしまうので、<b>パーサ側は 1 行も変えず</b>、
 * 「成功する前半を別の入力として解析し直す」ほうを採った。
 * 解析は決定的なので、この再解析の観測は「その前半だけを書いた文書」の観測と完全に一致する。
 * 失敗時は切断位置を code point ごとに後退して探索する。全文が通る場合の追加解析は無い。
 *
 * <p><b>前半探しの量</b>（#294）。全部試すと、どの前半も成功しない文書（閉じていない括弧など）で文書の長さの
 * 2 乗の時間になるので、解析した前半の長さの合計を {@link #PREFIX_BUDGET_MIN} と文書の長さの
 * {@link #PREFIX_BUDGET_FACTOR} 倍の大きいほうまでにする。上限までは従来どおり全部の切り方を試すので、
 * 上限に収まる文書の結果は変わらない。上限に達したとき、最後に試した前半が入力の余り（{@code trailing_input}）で
 * 失敗していれば、入口がその前半を読み終えた位置（{@code offset}）で切る（入口はそこで止まったので、その間で
 * 切っても普通は同じところで止まる）。この跳び方も同じ量まで続け、それ以外の失敗か量の超過で、成功する前半は
 * 無いとみなす。Rust の {@code editor_support::longest_prefix} と同じ。
 *
 * <p>lexical（semantic tokens 用）は<b>要求されたときだけ</b>解析し直す。
 * {@code lexical=true} は Match 木を作らせるので、診断の経路には載せない。
 */
public final class Analysis {
    /**
     * 生成パーサへ渡す解析要求。診断を要求しない認識モード（失敗時は生成パーサが自分で解析し直す）。
     * 診断の文に使う「書ける終端」（D-171）は失敗時の解析し直しの中でだけ集まるので、成功する解析は遅くならない。
     */
    private static ParseOptions options(Map<String, TokenScanner> scanners, boolean requireFullInput, boolean lexical) {
        return new ParseOptions(false, requireFullInput, lexical, true, scanners, ParseOptions.DEFAULT_MAX_DEPTH, false, false)
            .withExpectedTerminals();
    }

    private final String uri;
    private final String text;
    private final Positions positions;
    private final Map<String, TokenScanner> scanners;
    private final ParseResult<?> primary;
    private final ParseResult<?> scoped;
    private final String scopedText;
    private final boolean scopedIsPrefix;
    private final int cutCp;
    private final RuntimeException failure;
    private final boolean skipped;
    private final Messages.Locale locale;
    private volatile Symbols symbols;
    private volatile List<ParseResult.Lexical> lexical;
    private volatile Map<String, List<__API_PACKAGE__.Capture>> catalogs;

    private Analysis(String uri, String text, Positions positions, Map<String, TokenScanner> scanners,
                     ParseResult<?> primary, ParseResult<?> scoped, String scopedText, boolean scopedIsPrefix,
                     int cutCp, RuntimeException failure, Messages.Locale locale) {
        this(uri, text, positions, scanners, primary, scoped, scopedText, scopedIsPrefix, cutCp, failure, locale, false);
    }

    private Analysis(String uri, String text, Positions positions, Map<String, TokenScanner> scanners,
                     ParseResult<?> primary, ParseResult<?> scoped, String scopedText, boolean scopedIsPrefix,
                     int cutCp, RuntimeException failure, Messages.Locale locale, boolean skipped) {
        this.locale = locale;
        this.skipped = skipped;
        this.uri = uri; this.text = text; this.positions = positions; this.scanners = scanners;
        this.primary = primary; this.scoped = scoped; this.scopedText = scopedText;
        this.scopedIsPrefix = scopedIsPrefix; this.cutCp = cutCp; this.failure = failure;
    }

    /** 大きすぎるので解析しない文書（#280）。位置の表も作らない。 */
    static Analysis skipped(String uri, String text, Messages.Locale locale) {
        return new Analysis(uri, text, new Positions(""), Map.of(), null, null, text, false, -1, null, locale, true);
    }

    /** 説明の文は日本語。 */
    public static Analysis of(String uri, String text, Map<String, TokenScanner> scanners) {
        return of(uri, text, scanners, Messages.Locale.JA);
    }

    /**
     * 診断の文を言語タグ（{@code en}・{@code en-US} など。無い・知らない言語なら日本語）で選ぶ。
     * 文法デバッガ（DAP）が {@code initialize} の {@code locale} で解析の失敗を報告するときに使う（#297）。
     */
    public static Analysis of(String uri, String text, Map<String, TokenScanner> scanners, String locale) {
        return of(uri, text, scanners, Messages.Locale.of(locale));
    }

    /** {@code locale} は、この文書の診断・補完・hover の文の言語（#272）。 */
    static Analysis of(String uri, String text, Map<String, TokenScanner> scanners, Messages.Locale locale) {
        var positions = new Positions(text);
        ParseResult<?> primary;
        try {
            primary = parse(text, options(scanners, true, false));
        } catch (RuntimeException | StackOverflowError error) {
            error.printStackTrace();
            return new Analysis(uri, text, positions, scanners, null, null, text, false, -1,
                error instanceof RuntimeException runtime ? runtime : new IllegalStateException(error.toString()), locale);
        }
        if (primary.ok())
            return new Analysis(uri, text, positions, scanners, primary, primary, text, false, -1, null, locale);
        var diagnostic = primary.diagnostics();
        int farthest = diagnostic == null ? positions.lengthCp()
            : Math.max(diagnostic.offset(), diagnostic.farthestCp());
        int limit = Math.max(0, Math.min(positions.lengthCp() - 1, farthest));
        // 入口に EOF がある文法では offset=0 のまま全文が巻き戻る。
        // requireFullInput=false でも EOF は消えないため、単独で成功する境界を探す。
        int cut = limit;
        long spent = 0;
        long budget = Math.max(PREFIX_BUDGET_MIN, (long) PREFIX_BUDGET_FACTOR * positions.lengthCp());
        int consumed = -1;
        while (cut > 0) {
            if (spent + cut > budget) {
                if (0 < consumed && consumed <= cut && spent + consumed <= budget * 2) cut = consumed;
                else break;
            }
            spent += cut;
            String head = text.substring(0, text.offsetByCodePoints(0, cut));
            consumed = -1;
            try {
                var prefix = parse(head, options(scanners, true, false));
                if (prefix.ok())
                    return new Analysis(uri, text, positions, scanners, primary, prefix, head, true, cut, null, locale);
                var failure = prefix.diagnostics();
                if (failure != null && "trailing_input".equals(failure.kind()) && failure.offset() < cut)
                    consumed = failure.offset();
            } catch (RuntimeException | StackOverflowError ignored) {
                // 前半の索引が得られなくても、全文の診断は保持する。
            }
            cut--;
        }
        return new Analysis(uri, text, positions, scanners, primary, null, text, false, -1, null, locale);
    }

    /** 前半探しで解析する code point の合計の下限（#294）。これ以下の文書（約 360 字まで）は、全部の切り方を試せる。 */
    static final long PREFIX_BUDGET_MIN = 1 << 16;
    /** 前半探しで解析する code point の合計を、文書の長さの何倍までにするか（#294）。 */
    static final int PREFIX_BUDGET_FACTOR = 8;

    private static ParseResult<?> parse(String source, ParseOptions options) {
        return __PARSER_CLASS__.parseEntry(LanguageServerImpl.GRAMMAR, LanguageServerImpl.ENTRY, source, options);
    }

    /** code point 単位で先頭 {@code cut} 個を取り出す。 */
    static String head(String text, int cut) {
        int index = 0;
        for (int remaining = cut; remaining > 0 && index < text.length(); remaining--)
            index += Character.charCount(text.codePointAt(index));
        return text.substring(0, index);
    }

    public String uri() { return uri; }
    /** 編集者に見せる文の言語。 */
    Messages.Locale locale() { return locale; }
    public String text() { return text; }
    public Positions positions() { return positions; }
    public ParseResult<?> primary() { return primary; }
    /** 解析器自身が投げた例外（普通は null）。stack の溢れは {@code IllegalStateException} に包む。 */
    public RuntimeException failure() { return failure; }
    /** 大きすぎるので解析しなかった文書か。 */
    public boolean skipped() { return skipped; }
    /** scope 観測・lexical の出所。無ければ null。 */
    public ParseResult<?> scoped() { return scoped; }
    /** {@link #scoped()} が「単独で成功する正常前半」なら true。診断にその旨を書く。 */
    public boolean scopedIsPrefix() { return scopedIsPrefix; }
    /** 前半を切った code point 位置（切っていなければ -1）。 */
    public int cutCp() { return cutCp; }

    public ParseResult.Scope scope() { return scoped == null ? null : scoped.scope(); }

    /** semantic tokens 用の終端一覧。要求されたときだけ解析し直して覚える。 */
    public List<ParseResult.Lexical> lexical() {
        if (lexical != null) return lexical;
        if (scoped == null) return lexical = List.of();
        try {
            lexical = parse(scopedText, options(scanners, true, true)).lexical();
        } catch (RuntimeException error) {
            lexical = List.of();
        }
        return lexical;
    }

    /** 修正候補に対して回復なしで全文解析が成功するか調べる。 */
    boolean parsesCleanly(String candidate) {
        try {
            var result = parse(candidate, options(scanners, true, false));
            return result.ok() && result.recoveries().isEmpty();
        } catch (RuntimeException error) {
            return false;
        }
    }

    /** 整形前後の構文とトークンを、ソース座標を除いて照合する。 */
    boolean preservesSyntax(String candidate) {
        try {
            var next = parse(candidate, options(scanners, true, true));
            return next.ok() && next.recoveries().isEmpty()
                && syntax(lexical()).equals(syntax(next.lexical()));
        } catch (RuntimeException error) {
            return false;
        }
    }

    private record SyntaxItem(String expression, String token) {}

    private static List<SyntaxItem> syntax(List<ParseResult.Lexical> items) {
        return items.stream().map(item -> new SyntaxItem(item.exprId(), item.token())).toList();
    }

    public Symbols symbols() {
        if (symbols == null) symbols = Symbols.of(this);
        return symbols;
    }

    /** 外部カタログを指定したときだけ公開 capture 出現表を要求する。 */
    public Map<String, List<__API_PACKAGE__.Capture>> catalogs() {
        if (catalogs != null) return catalogs;
        if (scoped == null) return catalogs = Map.of();
        return catalogs = parse(scopedText, options(scanners, !scopedIsPrefix, false)
            .withObservations(true, false)).catalogs();
    }
}
