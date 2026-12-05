package parity.lsp.dap;

import java.util.List;
import java.util.Optional;
import parity.generated.Stage5AST;

public class Stage5Bridge implements EvaluatorBridge {
    private int total;

    @Override public void onLaunch(String program, String text, Object root) {
        total = sum(root);
    }

    private static int sum(Object node) {
        return switch (node) {
            case Stage5AST.Program program -> program.items().stream().mapToInt(Stage5Bridge::sum).sum();
            case Stage5AST.Block block -> block.items().stream().mapToInt(Stage5Bridge::sum).sum();
            case Stage5AST.Let let -> Integer.parseInt(let.value());
            default -> 0;
        };
    }

    private NamedValue detail() {
        return new NamedValue("total", Integer.toString(total), "number");
    }

    @Override public List<NamedValue> variables(Object node) {
        return List.of(new NamedValue("evaluator", "state", "object", List.of(detail())));
    }

    @Override public Optional<Evaluation> evaluate(String expression, Object node, String context) {
        return switch (expression) {
            case "total" -> Optional.of(new Evaluation(Integer.toString(total), "number"));
            case "details" -> Optional.of(new Evaluation("state", "object", List.of(detail())));
            case "long" -> Optional.of(new Evaluation("x".repeat(199) + "😀", "text"));
            default -> Optional.empty();
        };
    }

    @Override public Optional<Evaluation> setVariable(String reference, String name, String value, Object node) {
        if (node == null || !"total".equals(name) || !"1".equals(reference)) return Optional.empty();
        total = Integer.parseInt(value);
        return evaluate("total", node, null);
    }
}
