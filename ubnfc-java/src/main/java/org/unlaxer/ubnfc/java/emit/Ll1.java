package org.unlaxer.ubnfc.java.emit;

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Set;
import java.util.function.Predicate;
import java.util.stream.Collectors;
import org.unlaxer.ubnfc.java.ir.GrammarIr;
import org.unlaxer.ubnfc.java.ir.GrammarIr.*;
import org.unlaxer.ubnfc.java.emit.Prediction.Ranges;

/** Java の意味論から命令・遷移の再検証を行い、認識専用の関数へ開く閉領域を選ぶ。 */
final class Ll1 {
    private final List<Ll1State> table;
    private final Map<String, Integer> roots = new LinkedHashMap<>();
    private final Set<Integer> emitted = new HashSet<>();
    private final Scanning scanning;
    private final Map<String, Integer> exprIds;
    /** 規則本体の式 id → 規則 id。 */
    private final Map<String, String> ruleBodies = new HashMap<>();
    private final Set<Integer> calling = new HashSet<>();
    private List<First> first;

    // depth は入力を進める前に入り得る規則数。選択で省く失敗候補の深さも含む。
    private record First(Ranges chars, boolean nullable, int depth) {
        First then(First next) { return new First(chars.union(next.chars), next.nullable, Math.max(depth, next.depth)); }
        First or(First next) { return new First(chars.union(next.chars), nullable || next.nullable, Math.max(depth, next.depth)); }
        boolean same(First next) { return depth == next.depth && nullable == next.nullable && chars.equalsRanges(next.chars); }
    }

    Ll1(GrammarIr ir, Map<String, Expr> expressions, Map<String, Rule> rules, Map<String, Token> tokens,
        Predicate<String> memoized, Scanning scanning, Map<String, Integer> exprIds) {
        this.table = ir.plan().ll1();
        this.scanning = scanning;
        this.exprIds = exprIds;
        rules.values().forEach(rule -> ruleBodies.put(rule.body(), rule.symbolId()));
        if (table.isEmpty() || !ir.semantics().scope().effects().isEmpty() || !ir.semantics().recovery().isEmpty()) return;
        var ids = new HashSet<String>();
        for (Ll1State state : table) if (!ids.add(state.exprId())) return;
        var blocked = new HashSet<String>();
        ir.semantics().normalizations().forEach(n -> blocked.add(n.ruleId()));
        rules.values().stream().filter(r -> r.operator() != null).forEach(r -> blocked.add(r.symbolId()));
        var trivia = new HashSet<String>();
        ir.semantics().trivia().insertionPlan().forEach(t -> trivia.add(t.boundary().ownerExprId()));
        for (Ll1State state : table) {
            Expr expr = expressions.get(state.exprId());
            if (expr == null || blocked.contains(expr.ruleId()) || trivia.contains(expr.id())
                || !"inherit".equals(expr.execution().childMode())
                || !matches(state.operation(), expr.node(), rules, tokens)) return;
        }
        if (!verifyFirst()) return;
        var choices = new HashMap<String, ChoicePlan>();
        ir.plan().choices().forEach(plan -> choices.putIfAbsent(plan.exprId(), plan));
        var starts = new HashMap<String, MayStart>();
        ir.analysis().expressions().forEach(expr -> starts.put(expr.exprId(), expr.mayStart()));
        for (Ll1State state : table) {
            if (!state.operation().kind().equals("choice")) continue;
            ChoicePlan plan = choices.get(state.exprId());
            ExprNode node = expressions.get(state.exprId()).node();
            if (plan != null && !plan.fallback().equals("fullChoice")
                && (plan.strategy().equals("predict") || node.selection().equals("predictive"))) {
                for (var transition : state.operation().transitions()) {
                    MayStart start = starts.get(target(transition.target()));
                    if (start == null) return;
                    if (JavaEmitter.usesFirstFilter(start)) {
                        Ranges eligible = ranges(start.ranges());
                        if (eligible == null || !covers(eligible, first.get(transition.target()).chars())) return;
                    }
                }
            }
        }
        for (int i = 0; i < table.size(); i++) {
            Ll1State state = table.get(i);
            if (!Boolean.TRUE.equals(state.root())) continue;
            if (scanned(i)) continue;
            var region = closure(i);
            if (region.size() < 3 || region.stream().map(table::get).map(Ll1State::operation)
                .noneMatch(op -> op.kind().equals("choice") || op.kind().equals("repeat"))) continue;
            if (region.stream().anyMatch(row -> memoized.test(table.get(row).exprId()))) continue;
            roots.put(state.exprId(), i);
            emitted.addAll(region(i));
        }
        findCalling();
    }

    private String target(Integer index) {
        return index != null && index >= 0 && index < table.size() ? table.get(index).exprId() : null;
    }

    private boolean matches(Ll1Operation op, ExprNode node, Map<String, Rule> rules, Map<String, Token> tokens) {
        return switch (node.kind()) {
            case "seq" -> op.kind().equals("sequence") && node.items().equals(op.targets().stream().map(this::target).toList());
            case "group" -> op.kind().equals("sequence") && op.targets().size() == 1
                && node.child().equals(target(op.targets().getFirst()));
            case "choice" -> !"longest".equals(node.selection()) && !"uniqueLongest".equals(node.selection()) && op.kind().equals("choice")
                && node.alternatives().equals(op.transitions().stream().map(t -> target(t.target())).toList());
            case "optional" -> op.kind().equals("optional") && node.child().equals(target(op.target()));
            case "repeat" -> Integer.valueOf(0).equals(node.max()) && Integer.valueOf(0).equals(node.min())
                ? op.kind().equals("empty")
                : op.kind().equals("repeat") && node.terminator() == null && !Integer.valueOf(0).equals(node.max())
                    && node.child().equals(target(op.target())) && node.min().equals(op.min()) && Objects.equals(node.max(), op.max());
            case "ruleRef" -> op.kind().equals("call") && rules.get(node.symbolId()).body().equals(target(op.target()));
            case "literal" -> op.kind().equals("literal") && Boolean.TRUE.equals(node.caseSensitive())
                && node.value().equals(op.value()) && !op.value().isEmpty()
                && op.value().codePoints().noneMatch(cp -> cp >= 0xd800 && cp <= 0xdfff)
                && Boolean.TRUE.equals(node.wordBoundary()) == Boolean.TRUE.equals(op.wordBoundary());
            case "eof" -> op.kind().equals("eof");
            case "any" -> matchesClass(op, scalars(0, Character.MAX_CODE_POINT));
            case "tokenRef" -> matchesToken(op, tokens.get(node.symbolId()).spec());
            default -> false;
        };
    }

    private static Ranges scalars(int lower, int upper) {
        return Ranges.of(Math.max(0, lower), Math.min(0xd7ff, upper))
            .union(Ranges.of(Math.max(0xe000, lower), Math.min(Character.MAX_CODE_POINT, upper)));
    }

    private static Ranges points(java.util.stream.IntStream points) {
        return points.mapToObj(cp -> scalars(cp, cp)).reduce(new Ranges(), Ranges::union);
    }

    private static boolean matchesToken(Ll1Operation op, TokenSpec spec) {
        Ranges alphabet = Ranges.of('A', 'Z').union(Ranges.of('a', 'z'));
        Ranges digits = Ranges.of('0', '9');
        return switch (spec.kind()) {
            case "eof" -> op.kind().equals("eof");
            case "any" -> matchesClass(op, scalars(0, Character.MAX_CODE_POINT));
            case "charRange" -> matchesClass(op, scalars(spec.min(), spec.max()));
            case "negation" -> {
                Ranges allowed = new Ranges();
                int start = 0;
                for (int cp : spec.excluded().codePoints().distinct().sorted().toArray()) {
                    allowed = allowed.union(scalars(start, cp - 1));
                    start = cp + 1;
                }
                yield matchesClass(op, allowed.union(scalars(start, Character.MAX_CODE_POINT)));
            }
            case "builtin" -> switch (spec.which()) {
                case "EndOfSource" -> op.kind().equals("eof");
                case "Digit" -> matchesClass(op, digits);
                case "Alphabet" -> matchesClass(op, alphabet);
                case "AlphabetUnderScore" -> matchesClass(op, alphabet.union(Ranges.single('_')));
                case "AlphabetNumericUnderScore" -> matchesClass(op, alphabet.union(digits).union(Ranges.single('_')));
                case "Space" -> matchesClass(op, Ranges.of(9, 13).union(Ranges.single(32)));
                case "CodePointSet" -> matchesClass(op, points(spec.codePoints().stream().mapToInt(Integer::intValue)));
                default -> false;
            };
            default -> false;
        };
    }

    private static boolean matchesClass(Ll1Operation op, Ranges expected) {
        if (!op.kind().equals("class")) return false;
        Ranges actual = ranges(op.ranges());
        return actual != null && expected.equalsRanges(actual);
    }

    /** IR が要求する昇順かつ重複のない Unicode scalar 区間。 */
    private static Ranges ranges(List<CharRange> input) {
        var result = new Ranges();
        int previous = -1;
        for (CharRange r : input) {
            if (r.start() <= previous || r.end() < r.start() || r.end() > Character.MAX_CODE_POINT
                || r.start() <= 0xdfff && r.end() >= 0xd800) return null;
            result = result.union(Ranges.of(r.start(), r.end()));
            previous = r.end();
        }
        return result;
    }

    private static List<Integer> targets(Ll1Operation op) {
        return switch (op.kind()) {
            case "sequence" -> op.targets();
            case "choice" -> op.transitions().stream().map(Ll1Transition::target).toList();
            case "call", "repeat", "optional" -> List.of(op.target());
            default -> List.of();
        };
    }

    private Set<Integer> closure(int root) {
        var seen = new HashSet<Integer>();
        var pending = new ArrayDeque<Integer>();
        pending.push(root);
        while (!pending.isEmpty()) {
            int index = pending.pop();
            if (seen.add(index)) pending.addAll(targets(table.get(index).operation()));
        }
        return seen;
    }

    private boolean verifyFirst() {
        First empty = new First(new Ranges(), false, 0);
        first = new ArrayList<>(Collections.nCopies(table.size(), empty));
        // 右再帰は先頭の非 nullable な項で止まる。無消費で再帰する経路の深さは 33 で飽和する。
        for (int round = 0; round <= table.size() + 33; round++) {
            boolean changed = false;
            for (int i = 0; i < table.size(); i++) {
                First next = first(table.get(i).operation());
                if (!next.same(first.get(i))) { first.set(i, next); changed = true; }
            }
            if (!changed) return table.stream().allMatch(state -> verifyControl(state.operation()));
        }
        return false;
    }

    private First first(Ll1Operation op) {
        return switch (op.kind()) {
            case "class" -> new First(ranges(op.ranges()), false, 0);
            case "literal" -> new First(Ranges.single(op.value().codePointAt(0)), false, 0);
            case "eof", "empty" -> new First(new Ranges(), true, 0);
            case "optional", "repeat", "call" -> {
                First child = first.get(op.target());
                yield new First(child.chars(), child.nullable() || !op.kind().equals("call")
                    && (op.kind().equals("optional") || op.min() == 0),
                    Math.min(33, child.depth() + (op.kind().equals("call") ? 1 : 0)));
            }
            case "choice" -> {
                First result = new First(new Ranges(), false, 0);
                for (var transition : op.transitions()) result = result.or(first.get(transition.target()));
                yield result;
            }
            case "sequence" -> {
                First result = new First(new Ranges(), true, 0);
                for (int target : op.targets()) {
                    if (!result.nullable()) break;
                    result = result.then(first.get(target));
                }
                yield result;
            }
            default -> throw new IllegalStateException(op.kind());
        };
    }

    private boolean verifyControl(Ll1Operation op) {
        if (op.kind().equals("repeat")) return !first.get(op.target()).nullable();
        if (!op.kind().equals("choice")) return true;
        var seen = new Ranges();
        for (var transition : op.transitions()) {
            var actual = first.get(transition.target());
            var declared = ranges(transition.ranges());
            if (actual.nullable() || declared == null || !covers(declared, actual.chars())) return false;
            for (int[] a : seen.items())
                for (int[] b : declared.items())
                    if (a[0] <= b[1] && b[0] <= a[1]) return false;
            seen = seen.union(declared);
        }
        return true;
    }

    private static boolean covers(Ranges upper, Ranges lower) {
        return upper.union(lower).equalsRanges(upper);
    }

    boolean enabled() { return !roots.isEmpty(); }

    String fastPath(String id) {
        Integer root = roots.get(id);
        if (root == null) return "";
        String budget = calling.contains(root) ? ", s.ll1Budget(" + callLimit(root) + ")" : "";
        // 省いた候補の深さも数えているので、不一致は参照経路の失敗と同じ。読み直さずに失敗を返す（一括走査と同じ扱い）。
        return "if (s.ll1 && !f.invert && f.c == f.m && f.c >= s.ll1Resume) { int end = " + name(root)
            + "(s.chars, f.c" + budget + "); if (end >= -1) {" + (scanning.resetsToFalse(id, true) ? " f.reset = false;" : "")
            + " return s.recognizeLl1(end, f); } s.ll1Resume = Math.max(-2 - end, f.c + 1); }\n        ";
    }

    private String name(int state) { return "ll" + exprIds.get(table.get(state).exprId()); }

    /** 走査関数で済む状態か。その先の状態には関数を作らない。 */
    private boolean scanned(int state) { return scanning.isRoot(table.get(state).exprId()); }

    /** 根から、関数を作る状態（走査関数へ渡す状態を含む）。 */
    private Set<Integer> region(int root) {
        var seen = new HashSet<Integer>();
        var pending = new ArrayDeque<Integer>(List.of(root));
        while (!pending.isEmpty()) {
            int i = pending.pop();
            if (seen.add(i) && !scanned(i)) pending.addAll(targets(table.get(i).operation()));
        }
        return seen;
    }

    /** 1 つの規則の中で重なる関数の段数。式は木なので、Call をまたがなければ閉路は無い。 */
    private int height(int state) {
        Ll1Operation op = table.get(state).operation();
        if (scanned(state) || op.kind().equals("call")) return 1;
        return 1 + targets(op).stream().mapToInt(this::height).max().orElse(0);
    }

    /** 生成した関数が使う JVM stack を一定に保つ。呼出しは 32 段まで、関数の段数の合計は約 256 まで。 */
    private int callLimit(int root) {
        int tallest = region(root).stream().mapToInt(this::height).max().orElse(1);
        return Math.clamp(256 / tallest, 1, 32);
    }

    /** 残りの段数 {@code d} を受け取る状態（規則の呼出しか、深さを見る選択に届くもの）。 */
    private void findCalling() {
        for (int size = -1; size != calling.size(); ) {
            size = calling.size();
            for (int i : emitted) {
                Ll1Operation op = table.get(i).operation();
                if (!scanned(i) && (op.kind().equals("call") || op.kind().equals("choice") && first.get(i).depth() > 0
                    || targets(op).stream().anyMatch(calling::contains))) calling.add(i);
            }
        }
    }

    private String call(int target, String budget) {
        return name(target) + "(t, p" + (calling.contains(target) ? ", " + budget : "") + ")";
    }

    /**
     * 状態ごとの関数。{@code llN(t, p, d)} は式 N を位置 p から認識し、終わりの UTF-16 位置、不一致なら -1、
     * ここで決められなければ {@code -2 - 止まった位置} を返す。d は残りの規則の段数。Session には触れない。
     * 規則の入口は call の行き先の関数、出口はその戻り値。
     */
    String source() {
        var out = new StringBuilder();
        // 表の並びに依らず、式の順に出す。
        for (int state : emitted.stream().sorted(java.util.Comparator.comparing(i -> exprIds.get(table.get(i).exprId()))).toList()) {
            String rule = ruleBodies.get(table.get(state).exprId());
            if (rule != null) out.append("    /** LL(1): 規則 {@code ").append(rule).append("} の入口。 */\n");
            out.append("    private static int ").append(name(state)).append("(char[] t, int p")
                .append(calling.contains(state) ? ", int d" : "").append(") {\n        ")
                .append(body(state).replace("\n", "\n        ")).append("\n    }\n");
        }
        return out.toString();
    }

    private String body(int state) {
        Ll1Operation op = table.get(state).operation();
        if (scanned(state))
            return "long r = " + scanning.scan(table.get(state).exprId()) + "(t, p);\nreturn r < 0 ? -1 : (int) (r >>> 1);";
        return switch (op.kind()) {
            case "sequence" -> {
                if (op.targets().isEmpty()) yield "return p;";
                var s = new StringBuilder();
                for (int target : op.targets().subList(0, op.targets().size() - 1))
                    s.append("p = ").append(call(target, "d")).append("; if (p < 0) return p;\n");
                yield s.append("return ").append(call(op.targets().getLast(), "d")).append(";").toString();
            }
            case "choice" -> {
                // 省く候補も、先頭文字で確実に失敗するまでに深さ上限を超え得る。
                int depth = first.get(state).depth();
                var s = new StringBuilder(depth > 0 ? "if (d < " + depth + ") return -2 - p;\n" : "");
                s.append("int c = p < t.length ? t[p] : -1;\n");
                // 候補の先頭が ASCII だけなら、対になった surrogate はどの候補にも入らない。孤立 surrogate は参照経路が読む。
                boolean ascii = op.transitions().stream().allMatch(t -> ascii(t.ranges()));
                s.append(ascii ? "" : READ_PAIR);
                for (var transition : op.transitions())
                    if (!transition.ranges().isEmpty())
                        s.append("if (").append(condition(transition.ranges())).append(") return ")
                            .append(call(transition.target(), "d")).append(";\n");
                yield s.append(ascii ? LONE_PAIR : LONE).append("return -1;").toString();
            }
            case "optional" -> "int end = " + call(op.target(), "d") + ";\nreturn end == -1 ? p : end;";
            case "repeat" -> {
                boolean counted = op.min() > 0 || op.max() != null;
                yield (counted ? "int count = 0;\n" : "")
                    + "while (" + (op.max() == null ? "true" : "count < " + op.max()) + ") {\n"
                    + "    int end = " + call(op.target(), "d") + ";\n"
                    + "    if (end == -1) break;\n"
                    + "    if (end < 0) return end;\n"
                    + "    if (end == p) return -2 - p;\n"
                    + "    p = end;" + (counted ? " count++;" : "") + "\n}\n"
                    + (op.min() > 0 ? "return count < " + op.min() + " ? -1 : p;" : "return p;");
            }
            case "call" -> "return d == 0 ? -2 - p : " + call(op.target(), "d - 1") + ";";
            case "literal" -> {
                String word = op.value();
                int length = word.length();
                var s = new StringBuilder();
                if (length > 8) s.append("if (!Session.startsWith(t, p, ").append(JavaEmitter.q(word)).append(")");
                else {
                    s.append("if (p > t.length - ").append(length);
                    for (int i = 0; i < length; i++)
                        s.append(" || t[p").append(i == 0 ? "" : " + " + i).append("] != ").append((int) word.charAt(i));
                }
                if (op.wordBoundary()) s.append(" || p + ").append(length)
                    .append(" < t.length && Session.identifierChar(Session.cpAt(t, p + ").append(length).append("))");
                yield s.append(") return -1;\nreturn p + ").append(length).append(";").toString();
            }
            case "class" -> op.ranges().isEmpty() ? "return p < t.length && Character.isSurrogate(t[p]) ? -2 - p : -1;"
                : "int c = p < t.length ? t[p] : -1;\n" + READ_PAIR
                    + "if (" + condition(op.ranges()) + ") return p + Character.charCount(c);\n" + LONE + "return -1;";
            case "eof" -> "return p == t.length ? p : -1;";
            case "empty" -> "return p;";
            default -> throw new IllegalStateException(op.kind());
        };
    }

    private static final String READ_PAIR = "if (c >= 0xd800 && c <= 0xdfff) c = Session.cpAt(t, p);\n";
    /** Rust の scalar 区間外でも Java の参照経路は孤立 surrogate を読める。 */
    private static final String LONE = "if (c >= 0xd800 && c <= 0xdfff) return -2 - p;\n";
    private static final String LONE_PAIR = "if (c >= 0xd800 && c <= 0xdfff && Session.cpAt(t, p) == c) return -2 - p;\n";

    private static boolean ascii(List<CharRange> ranges) { return ranges.stream().allMatch(r -> r.end() < 0x80); }

    private static String condition(List<CharRange> ranges) {
        return ranges.stream().map(r -> r.start().equals(r.end()) ? "c == " + r.start()
            : "c >= " + r.start() + " && c <= " + r.end()).collect(Collectors.joining(" || "));
    }
}
