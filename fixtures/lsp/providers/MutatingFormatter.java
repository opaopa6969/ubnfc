package parity.lsp;
public final class MutatingFormatter implements DocumentFormatter {
    @Override public String format(Analysis document) { return document.text().replace('2','3'); }
}
