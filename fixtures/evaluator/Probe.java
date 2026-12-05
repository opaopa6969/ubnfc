package parity.evaluator;

import java.util.ArrayList;
import java.util.List;

public final class Probe extends HookProbeEvaluator<String> {
    @Override protected String evalLeaf(String text) { return text; }

    @Override protected String applyBinary(String op, String left, String right) {
        if (!op.equals("+")) throw new AssertionError(op);
        return Integer.toString(Integer.parseInt(left) + Integer.parseInt(right));
    }

    @Override protected String resolveVariable(String name) {
        return switch (name) {
            case "x" -> "3";
            case "y" -> "5";
            default -> throw new IllegalArgumentException("unknown variable: " + name);
        };
    }

    public static List<String> run(String source, boolean trace) {
        var parsed = HookProbeParser.parse(source);
        if (!parsed.ok() || parsed.consumedCp() != source.codePointCount(0, source.length())) {
            throw new AssertionError(parsed);
        }
        var ast = parsed.ast().orElseThrow();
        var out = new ArrayList<String>();
        var evaluator = new Probe();
        if (trace) evaluator.setDebugStrategy(new DebugStrategy() {
            @Override public void onEnter(HookProbeAST node) {
                out.add("enter " + node.getClass().getSimpleName());
            }

            @Override public void onExit(HookProbeAST node, Object result) {
                out.add("exit " + node.getClass().getSimpleName() + " " + result);
            }
        });
        try {
            out.add("value " + evaluator.eval(ast));
        } catch (IllegalArgumentException failure) {
            out.add("error " + failure.getMessage());
        }
        return out;
    }
}
