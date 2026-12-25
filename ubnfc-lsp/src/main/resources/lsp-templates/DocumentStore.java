package __PACKAGE__;

import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicLong;
import java.util.function.Supplier;

/**
 * 開いている文書の本文と、その本文に対する解析結果。
 * full sync（LSP {@code TextDocumentSyncKind.Full}）なので版ごとに丸ごと差し替える。
 *
 * <p>解析は 1 つの本文につき 1 回だけ、<b>最初に要るときに</b>行う。definition / hover / semantic tokens などの要求は
 * 同じ {@link Analysis} を読む（増分解析は無い＝D-060、が同じ本文を 2 度解析することもしない）。
 * 打鍵の途中の版は、要求も診断も来なければ解析しない（#280）。
 */
public final class DocumentStore {
    static final class Snapshot {
        private final Integer version;
        private final long revision;
        private Supplier<Analysis> source;
        private Analysis analysis;

        private Snapshot(Supplier<Analysis> source, Integer version, long revision) {
            this.source = source;
            this.version = version;
            this.revision = revision;
        }

        synchronized Analysis analysis() {
            if (analysis == null) {
                analysis = source.get();
                source = null;
            }
            return analysis;
        }

        Integer version() { return version; }
        String diagnosticId() { return Long.toString(revision); }
    }

    private final Map<String, Snapshot> documents = new ConcurrentHashMap<>();
    private final AtomicLong revisions = new AtomicLong();

    public void put(String uri, Analysis analysis) { put(uri, () -> analysis, null); }

    Snapshot put(String uri, Supplier<Analysis> analysis, Integer version) {
        var snapshot = new Snapshot(analysis, version, revisions.incrementAndGet());
        documents.put(uri, snapshot);
        return snapshot;
    }

    Snapshot snapshot(String uri) { return documents.get(uri); }
    public void remove(String uri) { documents.remove(uri); }

    public Analysis get(String uri) {
        var document = snapshot(uri);
        return document == null ? null : document.analysis();
    }
    public String text(String uri) {
        Analysis analysis = get(uri);
        return analysis == null ? null : analysis.text();
    }
    public java.util.Set<String> uris() { return documents.keySet(); }
}
