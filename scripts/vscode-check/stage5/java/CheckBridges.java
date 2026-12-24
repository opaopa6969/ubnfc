import java.math.BigDecimal;
import java.util.Optional;
import org.unlaxer.ubnfc.examples.stage5.generated.Stage5AST;
import org.unlaxer.ubnfc.examples.stage5.lsp.dap.EvaluatorBridge;

/** 実機確認で --evaluator に渡す bridge。内容は Stage5Scenario の試験用 bridge と同じ。 */
public final class CheckBridges {
    private CheckBridges() { }

    /** #76: {@code n > 0} だけを読み取り専用で評価する。 */
    public static final class Conditions implements EvaluatorBridge {
        @Override public boolean supportsConditionalBreakpoints() { return true; }
        @Override public Optional<Boolean> evaluateCondition(String expression, Object node) {
            return switch (expression) {
                case "n > 0" -> Optional.of(node instanceof Stage5AST.Let value
                    && value.name().equals("n") && new BigDecimal(value.value()).signum() > 0);
                case "failed" -> throw new IllegalArgumentException("評価失敗");
                default -> Optional.empty();
            };
        }
    }

    /** #80: 停止点ごとの合計を保存して戻す。 */
    public static class HistoricalTotals implements EvaluatorBridge {
        private record Total(BigDecimal value) implements Snapshot { }
        private BigDecimal total = BigDecimal.ZERO;

        @Override public void onLaunch(String program, String text, Object root) { total = BigDecimal.ZERO; }
        @Override public void onEnterNode(Object node) {
            if (node instanceof Stage5AST.Let value) total = total.add(new BigDecimal(value.value()));
        }
        @Override public Optional<Evaluation> evaluate(String expression, Object node, String context) {
            return "watch".equals(context) && "total".equals(expression)
                ? Optional.of(new Evaluation(total.toPlainString(), "number")) : Optional.empty();
        }
        @Override public boolean supportsReverseExecution() { return true; }
        @Override public Optional<Snapshot> snapshot() { return Optional.of(new Total(total)); }
        @Override public boolean restore(Snapshot snapshot) {
            if (!(snapshot instanceof Total restored)) return false;
            total = restored.value();
            return true;
        }
    }

    /** #80: 復元だけが失敗する。 */
    public static final class RejectingTotals extends HistoricalTotals {
        @Override public boolean restore(Snapshot snapshot) { return false; }
    }
}
