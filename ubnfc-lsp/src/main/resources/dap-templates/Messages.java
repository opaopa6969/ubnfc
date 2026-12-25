package __PACKAGE__;

/**
 * 文法デバッガが利用者に見せる文（#297）。LSP の {@code Messages} と同じ一覧（{@code messages.txt}）の、
 * 鍵が {@code DAP_} で始まる文だけを埋め込む。Rust の {@code messages.rs} と同じ鍵・同じ文。
 *
 * <p>言語は DAP の {@code initialize} の {@code locale} で選ぶ。無い・知らない言語なら日本語。
 */
enum Messages {__MESSAGE_TABLE__;

    /** 文の言語。 */
    enum Locale {
        JA, EN;

        /** 言語タグ（{@code en}・{@code en-US} など）から選ぶ。大文字と小文字は区別しない。文字列でなければ無いものとして扱う。 */
        static Locale of(Object tag) {
            return tag instanceof String text && text.split("[-_]", 2)[0].equalsIgnoreCase("en") ? EN : JA;
        }

        /** LSP の診断の文を同じ言語で作るときに渡す言語タグ。 */
        String tag() { return this == EN ? "en" : "ja"; }
    }

    private final String ja;
    private final String en;

    Messages(String ja, String en) {
        this.ja = ja;
        this.en = en;
    }

    /** 選んだ言語の文。{@code {0}} {@code {1}} … に引数を入れる。引数の中の {@code {0}} は置き換えない。 */
    String in(Locale locale, Object... args) {
        String template = locale == Locale.EN ? en : ja;
        var out = new StringBuilder();
        int at = 0;
        for (int open; (open = template.indexOf('{', at)) >= 0; ) {
            // 一覧の「{」は必ず {番号} の形（生成器の試験が確かめる）。
            int close = template.indexOf('}', open);
            out.append(template, at, open).append(args[Integer.parseInt(template.substring(open + 1, close))]);
            at = close + 1;
        }
        return out.append(template, at, template.length()).toString();
    }
}
