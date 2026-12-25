package __PACKAGE__;

/**
 * LSP が編集者に見せる文（#272、D-177）。Rust の {@code messages.rs} と同じ鍵・同じ文で、
 * どちらも生成器の 1 つの一覧（{@code messages.txt}）から埋め込む。
 *
 * <p>言語は LSP の {@code initialize} の {@code locale} で選ぶ。無い・知らない言語なら日本語。
 */
enum Messages {__MESSAGE_TABLE__;

    /** 文の言語。 */
    enum Locale {
        JA, EN;

        /** 言語タグ（{@code en}・{@code en-US} など）から選ぶ。大文字と小文字は区別しない。文字列でなければ無いものとして扱う。 */
        static Locale of(Object tag) {
            return tag instanceof String text && text.split("[-_]", 2)[0].equalsIgnoreCase("en") ? EN : JA;
        }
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

    /**
     * 生成パーサーの scope 診断の文を、選んだ言語で書く。パーサーの API は日本語の文だけを返すので、
     * {@link #UNDEFINED_SYMBOL} の形なら名前を取り出して書き直す。知らない形の文はそのまま返す。
     */
    static String scope(Locale locale, String message) {
        String template = UNDEFINED_SYMBOL.ja;
        int hole = template.indexOf("{0}");
        String head = template.substring(0, hole);
        String tail = template.substring(hole + 3);
        if (message.length() < head.length() + tail.length() || !message.startsWith(head) || !message.endsWith(tail)) return message;
        return UNDEFINED_SYMBOL.in(locale, message.substring(head.length(), message.length() - tail.length()));
    }
}
