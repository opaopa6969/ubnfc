package generated.api;

/** Versioned parser for a declared token. All positions are Unicode code points. */
public final class TokenAdapter {
    private TokenAdapter() {}

    @FunctionalInterface
    public interface Parser { Result parse(Context context); }

    public record Context(String source, String remaining, int position, int matchedPosition) {}

    public sealed interface Result permits Match, Mismatch {}
    public record Match(int length) implements Result {}
    public record Mismatch(int offset, String expected) implements Result {}
}
