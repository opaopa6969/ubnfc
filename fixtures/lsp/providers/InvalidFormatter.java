package parity.lsp;
public final class InvalidFormatter implements DocumentFormatter {
    @Override public String format(Analysis document) { return "構文不正"; }
}
