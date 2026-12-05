package parity.lsp;
public final class TestFormatter implements DocumentFormatter {
    @Override public String format(Analysis document) { return document.text().replace(", ",",").replace(",",", "); }
}
