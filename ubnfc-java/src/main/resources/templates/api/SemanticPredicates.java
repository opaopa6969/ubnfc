package generated.api;
import java.util.Collections;
import java.util.Set;
import java.util.TreeMap;
/**
 * {@code @predicate} の host 登録の純粋な述語の registry（#179、Classic SemanticPredicateBindings）。作成後は変わらない。
 * 述語は解析順・呼び出し回数を観測してはいけない（診断の再解析・backtrack で同じ候補を再び評価する）。
 */
public final class SemanticPredicates {
    /** 候補。原文の text と、入力全体での半開の CP 範囲。CST ではない。 */
    public record Candidate(String text, int start, int end) {}
    /** 述語。例外は {@code predicate_error}（後の候補が隠せる {@code false} にはしない）。 */
    @FunctionalInterface
    public interface Predicate { boolean test(Candidate candidate) throws Exception; }
    private final TreeMap<String, Predicate> callbacks;
    private SemanticPredicates(TreeMap<String, Predicate> callbacks) { this.callbacks = callbacks; }
    public static SemanticPredicates of() { return new SemanticPredicates(new TreeMap<>()); }
    /** 名前は ASCII {@code [A-Za-z_][A-Za-z0-9_.-]*}（128 文字以下）、64 個まで。 */
    public SemanticPredicates with(String name, Predicate predicate) {
        if (name == null || name.isEmpty() || name.length() > 128 || !(Character.isLetter(name.charAt(0)) && name.charAt(0) < 0x80 || name.charAt(0) == '_')
            || !name.chars().allMatch(c -> c < 0x80 && (Character.isLetterOrDigit(c) || "_.-".indexOf(c) >= 0)))
            throw new IllegalArgumentException("invalid semantic predicate name");
        if (!callbacks.containsKey(name) && callbacks.size() >= 64) throw new IllegalArgumentException("at most 64 semantic predicates");
        var next = new TreeMap<>(callbacks);
        next.put(name, java.util.Objects.requireNonNull(predicate));
        return new SemanticPredicates(next);
    }
    public boolean contains(String name) { return callbacks.containsKey(name); }
    public Set<String> names() { return Collections.unmodifiableSet(callbacks.keySet()); }
    public Predicate callback(String name) { return callbacks.get(name); }
}
