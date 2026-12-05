package parity.lsp.dap;

import java.util.List;
import java.util.Optional;
import parity.generated.Stage5AST;

public class Stage5Bridge implements EvaluatorBridge {
    protected int total;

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

    public static class Conditional extends Stage5Bridge {
        @Override public boolean supportsConditionalBreakpoints() { return true; }

        @Override public Optional<Boolean> evaluateCondition(String expression, Object candidate) {
            return switch (expression) {
                case "true" -> Optional.of(true);
                case "false" -> Optional.of(false);
                case "only-b" -> {
                    if (!(candidate instanceof Stage5AST.Let let && "b".equals(let.name()))) {
                        throw new IllegalArgumentException("hit 前には評価しない");
                    }
                    yield Optional.of(true);
                }
                case "failure" -> throw new IllegalArgumentException("評価失敗");
                default -> Optional.empty();
            };
        }

        @Override public boolean supportsLogpointExpressions() { return true; }

        @Override public Optional<String> evaluateLogpointExpression(String expression, Object candidate) {
            if ("failure".equals(expression)) throw new IllegalArgumentException("評価失敗");
            return evaluate(expression, candidate, "logpoint").map(Evaluation::result);
        }
    }

    public static class Reversible extends Stage5Bridge {
        private record Saved(int total, int visits) implements Snapshot { }

        private int visits;
        private String restoreMode = "ready";
        private boolean skipSnapshot;

        @Override public void onLaunch(String program, String text, Object root) {
            total = 0;
            visits = 0;
            restoreMode = "ready";
            skipSnapshot = false;
        }

        @Override public void onEnterNode(Object node) {
            if (node instanceof Stage5AST.Let let) {
                total += Integer.parseInt(let.value());
                visits++;
            }
        }

        @Override public Optional<Evaluation> evaluate(String expression, Object node, String context) {
            if ("repl".equals(context)) {
                switch (expression) {
                    case "reject-restore", "throw-restore", "ready" -> {
                        restoreMode = expression;
                        return Optional.of(new Evaluation("ok", "text"));
                    }
                    case "skip-snapshot" -> {
                        skipSnapshot = true;
                        return Optional.of(new Evaluation("ok", "text"));
                    }
                }
            }
            if ("visits".equals(expression)) {
                return Optional.of(new Evaluation(Integer.toString(visits), "number"));
            }
            return super.evaluate(expression, node, context);
        }

        @Override public boolean supportsReverseExecution() { return true; }

        @Override public Optional<Snapshot> snapshot() {
            return skipSnapshot ? Optional.empty() : Optional.of(new Saved(total, visits));
        }

        @Override public boolean restore(Snapshot snapshot) {
            if ("throw-restore".equals(restoreMode)) {
                throw new IllegalStateException("評価器の復元失敗");
            }
            if ("reject-restore".equals(restoreMode) || !(snapshot instanceof Saved saved)) {
                return false;
            }
            total = saved.total();
            visits = saved.visits();
            return true;
        }
    }
}
