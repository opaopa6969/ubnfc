package __PACKAGE__;

import java.util.ArrayList;
import __PACKAGE__.Protocol.Hover;
import __PACKAGE__.Protocol.Position;

/**
 * カーソル下の記号・終端の説明。
 *
 * <p>説明文の出所は 3 段。
 * <ol>
 *   <li>規則の {@code @doc('…')} — IR の {@code semantics.rules[].annotations} に既に載っており、
 *       {@link Meta#RULE_DOC} として生成時に畳み込んである</li>
 *   <li>{@code @declares(description='…')}</li>
 *   <li>いずれも無ければ、記号の種類と宣言位置だけを出す</li>
 * </ol>
 */
public final class Hovers {
    private Hovers() {}

    public static Hover at(Analysis analysis, Position position) {
        int offset = analysis.positions().offsetOf(position);
        var locale = analysis.locale();
        var symbols = analysis.symbols();
        var symbol = symbols.at(offset);
        var lines = new ArrayList<String>();
        int startCp;
        int endCp;
        if (symbol != null) {
            startCp = symbol.offsetCp();
            endCp = symbol.endCp();
            lines.add((symbol.declaration() ? Messages.HOVER_DECLARATION : Messages.HOVER_REFERENCE).in(locale, symbol.name()));
            String ruleId = symbols.ruleAt(symbol.offsetCp());
            var declarations = symbols.definitions(symbol);
            if (!symbol.declaration()) {
                if (declarations.isEmpty()) lines.add(Messages.HOVER_UNDECLARED.in(locale));
                else for (var declaration : declarations) {
                    var at = analysis.positions().positionOf(declaration.offsetCp());
                    lines.add(Messages.HOVER_DECLARED_AT.in(locale, at.line() + 1, at.character() + 1));
                    if (ruleId == null) ruleId = symbols.ruleAt(declaration.offsetCp());
                }
            }
            String kind = Meta.RULE_KIND.get(ruleId);
            if (kind != null) lines.add(Messages.HOVER_KIND.in(locale, kind));
            String documentation = documentation(ruleId);
            if (documentation != null) lines.add(documentation);
        } else {
            var terminal = symbols.terminalAt(offset);
            if (terminal == null) return null;
            startCp = terminal.span().start();
            endCp = terminal.span().end();
            lines.add("`" + terminal.token() + "`");
            String rule = Meta.localName(terminal.ruleId());
            if (rule != null) lines.add(Messages.HOVER_RULE.in(locale, rule));
            String documentation = documentation(terminal.ruleId());
            if (documentation != null) lines.add(documentation);
        }
        return new Hover(String.join("\n\n", lines), analysis.positions().rangeOf(startCp, endCp));
    }

    private static String documentation(String ruleId) {
        String text = Meta.documentation(ruleId);
        return text == null || text.isBlank() ? null : text;
    }
}
