package parity.lsp;
import java.util.List;
public final class TestSignatures implements SignatureHelpProvider {
    @Override public List<String> triggerCharacters() { return List.of("(", ","); }
    @Override public Call at(Analysis document, int cursor) {
        String text=document.text();
        int start=text.indexOf('('), end=text.lastIndexOf(')');
        if (start<0) return null;
        if (end<0) end=text.length();
        int cut=text.offsetByCodePoints(0,cursor);
        int active=(int)text.substring(0,cut).chars().filter(c->c==',').count();
        return new Call(text.codePointCount(0,start+1),text.codePointCount(0,end),"sum(left, right)",List.of("left","right"),active);
    }
}
