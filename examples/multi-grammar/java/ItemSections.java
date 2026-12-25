package example.multi;

import example.multi.items.lsp.RegionProvider;
import java.util.List;

/**
 * 区画の切り出し（#275 の例）。1 つの文法 Items でも、{@code item} で始まる行ごとに別々に読む。
 * 書きかけの 1 行は自分の区画の中で誤りになり、下の宣言を巻き込まない。
 *
 * <pre>
 * java -cp … example.multi.items.lsp.ServerMain --regions example.multi.ItemSections
 * </pre>
 */
public final class ItemSections implements RegionProvider {
    @Override public List<Region> regions(String uri, String text) {
        return RegionProvider.sections(text, line -> line.stripLeading().startsWith("item"), "items");
    }
}
