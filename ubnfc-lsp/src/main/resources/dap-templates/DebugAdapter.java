package __PACKAGE__;

import java.io.BufferedInputStream;
import java.io.BufferedOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.io.UncheckedIOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.InvalidPathException;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.function.Supplier;
import java.util.regex.Pattern;
import __API_PACKAGE__.ParseOptions;
import __API_PACKAGE__.ParseResult;
import __API_PACKAGE__.TokenScanner;
import __LSP_PACKAGE__.Analysis;
import __LSP_PACKAGE__.Diagnostics;
import __LSP_PACKAGE__.Json;
import __LSP_PACKAGE__.LanguageServerImpl;
import __LSP_PACKAGE__.Meta;
import __LSP_PACKAGE__.Positions;
import __LSP_PACKAGE__.StdioFrames;

/**
 * __GRAMMAR__ 用に生成された<b>文法デバッガ</b>（DAP、opt-in feature）。
 *
 * <p>「文法デバッガ」とは、<b>入力をこの文法でどう構造化したか</b>をステップ実行で見せるもので、
 * 言語の意味論（式の値）は計算しない。旧スタック（{@code unlaxer-dsl} の {@code DAPGenerator}）の
 * base 生成と同じ立場で、評価器は言語作者が {@link EvaluatorBridge} で差し込む（issue #28 段階 4）。
 *
 * <h2>ステップの意味論</h2>
 * <p>{@code launch} で入力を生成パーサに掛け、得た<b>型付き AST を前順（親 → 子、子は文法の宣言順）
 * で平らにした列</b>をステップ列とする（{@link Steps}）。位置はステップの節点の範囲で、
 * {@code stackTrace} は根から現在の節点までの鎖をそのまま枠にする。
 * {@code stepIn} は列の次（＝子があれば最初の子）、{@code next} は<b>現在と同じか浅い深さ</b>の次、
 * {@code stepOut} は<b>より浅い深さ</b>の次、{@code continue} は<b>開始位置にブレークポイントがある</b>
 * 次のステップへ進む。いずれも進み先が無ければ {@code terminated}。
 * 旧スタックの token モードは<b>葉だけ</b>を左から右へ辿る後順で、{@code next} しか無かったため
 * 「入る／出る」を表せなかった。ubnfc は型付き AST を持っているので前順にし、
 * 親の枠が子より外側に来る（＝普通の debugger と同じ見え方になる）ようにした。
 */
public class DebugAdapter {
    /** variables の値の表示上限（旧 {@code TinyExpressionDapRuntimeBridge.VALUE_LIMIT} と同じ）。 */
    private static final int VALUE_LIMIT = 200;
    private static final int THREAD_ID = 1;
    private static final Pattern LOG_PART = Pattern.compile("\\{\\{|\\}\\}|\\{([^{}]+)\\}|[^{}]+");

    private final Map<String, TokenScanner> scanners;
    private final EvaluatorBridge bridge;

    /** 利用者へ返す失敗。文面をそのまま応答の {@code message} にする。 */
    private static final class RequestFailed extends RuntimeException {
        private static final long serialVersionUID = 1L;
        RequestFailed(String message) { super(message, null, false, false); }
    }

    private OutputStream output;
    private int seq;
    private boolean linesStartAt1 = true;
    private boolean columnsStartAt1 = true;
    /** 利用者に見せる文の言語。{@code initialize} の {@code locale} で選ぶ（#297）。 */
    private Messages.Locale locale = Messages.Locale.JA;

    private String program = "";
    private String text = "";
    private Positions positions = new Positions("");
    private ParseResult<?> result;
    private List<Steps.Step> steps = List.of();
    private record BreakpointSite(int line, int column) { }
    private record BreakpointTarget(int line, Integer column) {
        boolean matches(BreakpointSite site) {
            return line == site.line() && (column == null || column == site.column());
        }
    }
    private record LogPart(String text, boolean expression) { }

    private static final class RegisteredBreakpoint {
        final BreakpointTarget target;
        final String condition;
        final int hitCondition;
        final List<LogPart> logMessage;
        int hits;

        RegisteredBreakpoint(BreakpointTarget target, String condition, int hitCondition,
                List<LogPart> logMessage) {
            this.target = target;
            this.condition = condition;
            this.hitCondition = hitCondition;
            this.logMessage = logMessage;
        }

        boolean reachedHitCondition() {
            return hitCondition == 0 || ++hits == hitCondition;
        }
    }
    private final List<RegisteredBreakpoint> breakpoints = new ArrayList<>();
    private record StopSnapshot(int cursor, String reason, EvaluatorBridge.Snapshot evaluator,
            Map<RegisteredBreakpoint, Integer> hits) { }
    private final List<StopSnapshot> stopHistory = new ArrayList<>();
    private int cursor = -1;
    private boolean stopOnEntry = true;
    private boolean launched;
    private boolean terminated;

    /** variablesReference → その中身を作る手続き。stop のたびに作り直す。 */
    private final List<Supplier<List<Map<String, Object>>>> handles = new ArrayList<>();

    public DebugAdapter() { this(LanguageServerImpl.scanners(LanguageServerImpl.SCANNER_CLASS), EvaluatorBridge.NOOP); }

    public DebugAdapter(Map<String, TokenScanner> scanners) { this(scanners, EvaluatorBridge.NOOP); }

    public DebugAdapter(Map<String, TokenScanner> scanners, EvaluatorBridge bridge) {
        this.scanners = Map.copyOf(scanners);
        this.bridge = bridge == null ? EvaluatorBridge.NOOP : bridge;
    }

    /**
     * 1 本の接続を {@code disconnect} か入力の終わりまで処理する。要求は届いた順に 1 つずつ処理し、
     * その間に起きたイベントは応答より先に書く。
     */
    public void serve(InputStream in, OutputStream out) throws IOException {
        var input = new BufferedInputStream(in);
        output = new BufferedOutputStream(out);
        seq = 0;
        try {
            for (String body; (body = StdioFrames.read(input)) != null; ) {
                Map<String, Object> message;
                try {
                    message = Json.object(Json.read(body));
                } catch (IllegalArgumentException error) {
                    // seq が分からないので応答できない。
                    System.err.println("DAP の要求を読めません: " + error.getMessage());
                    continue;
                }
                if (!"request".equals(message.get("type"))) continue;
                String command = String.valueOf(message.get("command"));
                respond(message.get("seq"), command, message.get("arguments"));
                if (command.equals("disconnect")) return;
            }
        } catch (UncheckedIOException error) {
            throw error.getCause();
        }
    }

    private void respond(Object request, String command, Object arguments) {
        Map<String, Object> body = null;
        String failure = null;
        try {
            body = request(command, Json.object(arguments));
        } catch (RequestFailed | Json.ShapeException error) {
            failure = error.getMessage();
        } catch (UncheckedIOException error) {
            throw error;
        } catch (RuntimeException | StackOverflowError error) {
            error.printStackTrace();
            failure = "Internal error.";
        }
        send(Json.of("type", "response", "seq", ++seq, "request_seq", request, "command", command,
            "success", failure == null, "message", failure, "body", body));
    }

    /** 応答の {@code body}。返すものが無ければ null。 */
    private Map<String, Object> request(String command, Map<String, Object> args) {
        switch (command) {
            case "initialize": return initialize(args);
            case "launch": launch(args); return null;
            case "configurationDone": configurationDone(); return null;
            case "breakpointLocations": return Json.of("breakpoints", breakpointLocations(args));
            case "setBreakpoints": return Json.of("breakpoints", setBreakpoints(args));
            case "continue":
                if (!terminated) resume();
                return Json.of("allThreadsContinued", true);
            case "next": next(); return null;
            case "stepIn": stepIn(); return null;
            case "stepOut": stepOut(); return null;
            case "stepBack": moveBack(command, false); return null;
            case "reverseContinue": moveBack(command, true); return null;
            case "pause": pause(); return null;
            case "disconnect": return null;
            case "threads":
                return Json.of("threads", List.of(Json.of("id", THREAD_ID, "name", "__GRAMMAR__ parse")));
            case "stackTrace": return stackTrace(args);
            case "scopes": return Json.of("scopes", scopes(args));
            case "variables": return Json.of("variables", variables(args));
            case "evaluate": return evaluate(args);
            case "setVariable": return setVariable(args);
            case "setExpression":
                throw new RequestFailed(Messages.DAP_SET_EXPRESSION.in(locale));
            default: throw new RequestFailed("Unsupported request method: " + command);
        }
    }

    private void send(Map<String, Object> message) {
        try {
            StdioFrames.write(output, message);
        } catch (IOException error) {
            throw new UncheckedIOException(error);
        }
    }

    private void event(String event, Map<String, Object> body) {
        send(Json.of("type", "event", "seq", ++seq, "event", event, "body", body));
    }

    // ---- 起動 --------------------------------------------------------------

    private Map<String, Object> initialize(Map<String, Object> args) {
        linesStartAt1 = !Boolean.FALSE.equals(args.get("linesStartAt1"));
        columnsStartAt1 = !Boolean.FALSE.equals(args.get("columnsStartAt1"));
        locale = Messages.Locale.of(args.get("locale"));
        // watch は停止中の evaluate(context=watch)。DAP に独立した watch capability はない。
        // hover の自動評価は通知しない。項目の順は DAP の Capabilities の宣言順。
        return Json.of(
            "supportsConfigurationDoneRequest", true,
            "supportsConditionalBreakpoints", bridge.supportsConditionalBreakpoints(),
            "supportsHitConditionalBreakpoints", true,
            "supportsEvaluateForHovers", false,
            "exceptionBreakpointFilters", List.of(),
            "supportsStepBack", bridge.supportsReverseExecution(),
            "supportsSetVariable", false,
            "supportsLogPoints", true,
            "supportsSetExpression", false,
            "supportsTerminateRequest", false,
            "supportsBreakpointLocationsRequest", true);
    }

    private void launch(Map<String, Object> arguments) {
        // initialized は launch の中で送る（旧スタックと同じ）。こうすると setBreakpoints が
        // 「解析済みのステップ列」を見られるので、verified をその場で判定できる。
        // 1 要求ずつ処理するので、次の要求はこの launch が返るまで読まれない。
        event("initialized", null);
        // 再 launch は失敗で終わった場合も次のセッションから独立する。
        terminated = false;
        cursor = -1;
        steps = List.of();
        breakpoints.clear();
        stopHistory.clear();
        handles.clear();
        result = null;
        program = string(arguments.get("program"));
        stopOnEntry = !Boolean.FALSE.equals(arguments.get("stopOnEntry"));
        launched = true;
        if (program.isBlank()) { fail(Messages.DAP_NO_PROGRAM.in(locale)); return; }
        try {
            text = Files.readString(Path.of(program), StandardCharsets.UTF_8);
        } catch (Exception error) {
            fail(Messages.DAP_UNREADABLE.in(locale, program, error.getClass().getSimpleName()));
            return;
        }
        positions = new Positions(text);
        try {
            result = __PARSER_CLASS__.parseEntry(LanguageServerImpl.GRAMMAR, LanguageServerImpl.ENTRY, text,
                new ParseOptions(true, true, false, true, scanners, ParseOptions.DEFAULT_MAX_DEPTH));
        } catch (RuntimeException error) {
            fail(Messages.DAP_PARSER_ERROR.in(locale, error));
            return;
        }
        if (!result.ok() || result.ast().isEmpty()) { fail(null); return; }
        steps = Steps.of(result.ast().get(), result.nodeSpans());
        bridge.onLaunch(program, text, result.ast().get());
        output("stdout", "Parsed " + program + ": " + steps.size() + " AST node step(s)\n");
    }

    /** 解析に失敗した。LSP と同じ文面の診断を {@code output} で流してから終了する。 */
    private void fail(String message) {
        if (message != null) output("stderr", message + "\n");
        else
            for (var diagnostic : Diagnostics.of(Analysis.of(uri(), text, scanners, locale.tag()))) {
                var start = diagnostic.range().start();
                output("stderr", program + ":" + (start.line() + 1) + ":" + (start.character() + 1)
                    + ": " + diagnostic.severity() + ": " + diagnostic.message() + "\n");
            }
        steps = List.of();
        terminate();
    }

    private String uri() { return Path.of(program.isBlank() ? "." : program).toUri().toString(); }

    private void configurationDone() {
        if (terminated || steps.isEmpty()) return;
        if (stopOnEntry) move(0, "entry"); else resume();
    }

    // ---- ブレークポイント ---------------------------------------------------

    private List<Map<String, Object>> breakpointLocations(Map<String, Object> args) {
        if (terminated || !matchesSource(args)) return List.of();

        int firstLine = Json.integer(args, "line", 0);
        int lastLine = Json.integer(args, "endLine", firstLine);
        int firstColumn = Json.integer(args, "column", column(0));
        int lastColumn = Json.integer(args, "endColumn", Integer.MAX_VALUE);
        if (firstLine < line(0) || lastLine < firstLine || firstColumn < column(0) || lastColumn < column(0)) return List.of();

        return steps.stream().map(this::siteOf)
            .filter(site -> site.line() >= firstLine && site.line() <= lastLine)
            .filter(site -> site.line() != firstLine || site.column() >= firstColumn)
            .filter(site -> site.line() != lastLine || site.column() <= lastColumn)
            .distinct().sorted(Comparator.comparingInt(BreakpointSite::line).thenComparingInt(BreakpointSite::column))
            .map(site -> Json.of("line", site.line(), "column", site.column())).toList();
    }

    private List<Map<String, Object>> setBreakpoints(Map<String, Object> args) {
        boolean sameSource = matchesSource(args);
        if (sameSource) breakpoints.clear();
        var out = new ArrayList<Map<String, Object>>();
        for (var item : Json.array(args.get("breakpoints"))) {
            var request = Json.object(item);
            var target = new BreakpointTarget(Json.integer(request, "line", 0), Json.integer(request, "column"));
            String condition = Json.text(request, "condition");
            String log = Json.text(request, "logMessage");
            int hitCondition = parseHitCondition(Json.text(request, "hitCondition"));
            String reason = null;
            List<LogPart> logMessage = null;
            if (!sameSource) reason = Messages.DAP_OTHER_SOURCE.in(locale);
            else if (condition != null && !bridge.supportsConditionalBreakpoints())
                reason = Messages.DAP_CONDITION_NEEDS_BRIDGE.in(locale);
            else if (hitCondition < 0)
                reason = Messages.DAP_HIT_CONDITION.in(locale);
            else if (terminated || steps.stream().map(this::siteOf).noneMatch(target::matches))
                reason = target.column() == null
                    ? Messages.DAP_NO_NODE_ON_LINE.in(locale)
                    : Messages.DAP_NO_NODE_AT.in(locale);
            else if (log != null) {
                logMessage = parseLogMessage(log);
                if (logMessage == null) reason = Messages.DAP_LOGPOINT_SYNTAX.in(locale);
                else if (logMessage.stream().anyMatch(LogPart::expression) && !bridge.supportsLogpointExpressions())
                    reason = Messages.DAP_LOGPOINT_NEEDS_BRIDGE.in(locale);
            }
            if (reason == null) breakpoints.add(new RegisteredBreakpoint(target, condition, hitCondition, logMessage));
            out.add(Json.of("verified", reason == null, "message", reason, "line", target.line(), "column", target.column()));
        }
        return out;
    }

    private static int parseHitCondition(String expression) {
        if (expression == null) return 0;
        if (!expression.matches("[0-9]+")) return -1;
        try {
            int threshold = Integer.parseInt(expression);
            return threshold > 0 ? threshold : -1;
        } catch (NumberFormatException error) {
            return -1;
        }
    }

    private static List<LogPart> parseLogMessage(String message) {
        var parts = new ArrayList<LogPart>();
        var matcher = LOG_PART.matcher(message);
        int end = 0;
        while (matcher.find()) {
            if (matcher.start() != end) return null;
            end = matcher.end();
            String expression = matcher.group(1);
            if (expression != null) {
                if (expression.isBlank()) return null;
                parts.add(new LogPart(expression.strip(), true));
            } else {
                String literal = matcher.group();
                if (literal.equals("{{") || literal.equals("}}")) literal = literal.substring(0, 1);
                parts.add(new LogPart(literal, false));
            }
        }
        if (end != message.length()) return null;
        return List.copyOf(parts);
    }

    private BreakpointSite siteOf(Steps.Step step) {
        var position = positions.positionOf(step.startCp());
        return new BreakpointSite(line(position.line()), column(position.character()));
    }

    /** 要求の {@code source} が、いま読んでいる入力か。 */
    private boolean matchesSource(Map<String, Object> args) {
        String path = Json.text(Json.object(args.get("source")), "path");
        if (path == null || path.isBlank() || program.isBlank()) return false;
        try {
            return Path.of(program).toAbsolutePath().normalize().equals(Path.of(path).toAbsolutePath().normalize());
        } catch (InvalidPathException error) {
            return false;
        }
    }

    // ---- 実行 --------------------------------------------------------------

    private void resume() {
        for (int at = cursor + 1; !breakpoints.isEmpty() && at < steps.size(); at++) {
            var step = steps.get(at);
            var site = siteOf(step);
            boolean shouldStop = false;
            for (var breakpoint : breakpoints) {
                if (!breakpoint.target.matches(site) || !breakpoint.reachedHitCondition()) continue;
                if (breakpoint.logMessage == null) {
                    if (!shouldStop) shouldStop = conditionMatches(breakpoint, step);
                } else if (conditionMatches(breakpoint, step)) {
                    emitLogpoint(breakpoint.logMessage, step);
                }
            }
            if (shouldStop) {
                move(at, "breakpoint");
                return;
            }
        }
        terminate();
    }

    private boolean conditionMatches(RegisteredBreakpoint breakpoint, Steps.Step step) {
        if (breakpoint.condition == null) return true;
        try {
            var result = bridge.evaluateCondition(breakpoint.condition, step.node());
            if (result.isPresent()) return result.get();
            output("stderr", Messages.DAP_CONDITION_UNKNOWN.in(locale) + "\n");
        } catch (RuntimeException error) {
            output("stderr", Messages.DAP_CONDITION_FAILED.in(locale) + "\n");
        }
        return false;
    }

    private void emitLogpoint(List<LogPart> parts, Steps.Step step) {
        var message = new StringBuilder();
        for (var part : parts) {
            if (!part.expression()) {
                message.append(part.text());
                continue;
            }
            try {
                var value = bridge.evaluateLogpointExpression(part.text(), step.node());
                if (value.isPresent()) {
                    message.append(value.get());
                    continue;
                }
                output("stderr", Messages.DAP_LOGPOINT_UNKNOWN.in(locale) + "\n");
            } catch (RuntimeException error) {
                output("stderr", Messages.DAP_LOGPOINT_FAILED.in(locale) + "\n");
            }
            return;
        }
        output("console", message.append('\n').toString());
    }

    private void next() {
        if (terminated) return;
        int depth = current() == null ? Integer.MAX_VALUE : current().depth();
        for (int at = cursor + 1; at < steps.size(); at++)
            if (steps.get(at).depth() <= depth) { move(at, "step"); return; }
        terminate();
    }

    private void stepIn() {
        if (terminated) return;
        if (cursor + 1 < steps.size()) move(cursor + 1, "step"); else terminate();
    }

    private void moveBack(String request, boolean toBreakpoint) {
        if (!bridge.supportsReverseExecution())
            throw new RequestFailed(Messages.DAP_REVERSE_UNSUPPORTED.in(locale, request));
        int target = stopHistory.size() - 2;
        if (terminated || target < 0) throw new RequestFailed(Messages.DAP_NO_EARLIER_STOP.in(locale));
        if (toBreakpoint) {
            while (target > 0 && !"breakpoint".equals(stopHistory.get(target).reason())) target--;
        }
        var snapshot = stopHistory.get(target);
        boolean restored;
        try {
            restored = bridge.restore(snapshot.evaluator());
        } catch (RuntimeException error) {
            restored = false;
        }
        if (!restored) throw new RequestFailed(Messages.DAP_RESTORE_FAILED.in(locale));

        cursor = snapshot.cursor();
        for (var breakpoint : breakpoints) breakpoint.hits = snapshot.hits().getOrDefault(breakpoint, 0);
        stopHistory.subList(target + 1, stopHistory.size()).clear();
        stop(toBreakpoint ? snapshot.reason() : "step");
    }

    private void stepOut() {
        if (terminated) return;
        int depth = current() == null ? 0 : current().depth();
        for (int at = cursor + 1; at < steps.size(); at++)
            if (steps.get(at).depth() < depth) { move(at, "step"); return; }
        terminate();
    }

    /**
     * 止めるものが無い（ステップ列は {@code launch} のときに全部できていて、走り続ける実行が無い）。
     * ただし黙って成功だけ返すと編集者が「一時停止中」のまま待つので、
     * いま止まっている位置で {@code stopped(pause)} を返し直す。状態は変えない。
     */
    private void pause() {
        if (!terminated && current() != null) stop("pause");
    }

    private void move(int at, String reason) {
        var previous = current();
        if (previous != null) bridge.onExitNode(previous.node());
        cursor = at;
        bridge.onEnterNode(steps.get(at).node());
        recordStop(reason);
        stop(reason);
    }

    private void recordStop(String reason) {
        if (!bridge.supportsReverseExecution()) return;
        Optional<EvaluatorBridge.Snapshot> snapshot;
        try {
            snapshot = bridge.snapshot();
        } catch (RuntimeException error) {
            snapshot = Optional.empty();
        }
        if (snapshot.isEmpty()) {
            stopHistory.clear();
            return;
        }
        var hits = new LinkedHashMap<RegisteredBreakpoint, Integer>();
        for (var breakpoint : breakpoints) if (breakpoint.hits != 0) hits.put(breakpoint, breakpoint.hits);
        stopHistory.add(new StopSnapshot(cursor, reason, snapshot.get(), Map.copyOf(hits)));
    }

    private void stop(String reason) {
        handles.clear();
        event("stopped", Json.of("reason", reason, "threadId", THREAD_ID, "allThreadsStopped", true));
    }

    private void terminate() {
        if (terminated) return;
        terminated = true;
        cursor = -1;
        stopHistory.clear();
        if (launched && !program.isBlank()) output("stdout", "Completed: " + program + "\n");
        event("terminated", Json.of());
        event("exited", Json.of("exitCode", 0));
    }

    // ---- 状態の問い合わせ ---------------------------------------------------

    private Map<String, Object> stackTrace(Map<String, Object> args) {
        var current = current();
        if (current == null) return Json.of("stackFrames", List.of(), "totalFrames", 0);
        // 根 → 現在の鎖を、DAP の並び（0 が現在）に合わせて反転する。
        var chain = Steps.chain(steps, current.index());
        var frames = new ArrayList<Map<String, Object>>();
        for (int i = chain.size() - 1; i >= 0; i--) {
            var step = chain.get(i);
            var start = positions.positionOf(step.startCp());
            var end = positions.positionOf(step.endCp());
            frames.add(Json.of("id", step.index() + 1, "name", step.typeName(), "source", source(),
                "line", line(start.line()), "column", column(start.character()),
                "endLine", line(end.line()), "endColumn", column(end.character())));
        }
        int from = Math.min(frames.size(), Math.max(0, Json.integer(args, "startFrame", 0)));
        int levels = Json.integer(args, "levels", 0);
        int to = levels <= 0 ? frames.size() : from + Math.min(levels, frames.size() - from);
        return Json.of("stackFrames", frames.subList(from, to), "totalFrames", frames.size());
    }

    private List<Map<String, Object>> scopes(Map<String, Object> args) {
        var step = stepAt(Json.integer(args, "frameId", 0) - 1);
        if (step == null) return List.of();
        var out = new ArrayList<Map<String, Object>>();
        out.add(scope("AST node", () -> nodeVariables(step)));
        var symbols = visibleSymbols(step);
        if (!symbols.isEmpty()) out.add(scope("Symbols", () -> symbols));
        return out;
    }

    private Map<String, Object> scope(String name, Supplier<List<Map<String, Object>>> contents) {
        return Json.of("name", name, "variablesReference", handle(contents), "expensive", false);
    }

    private List<Map<String, Object>> variables(Map<String, Object> args) {
        int reference = Json.integer(args, "variablesReference", 0);
        return reference >= 1 && reference <= handles.size() ? handles.get(reference - 1).get() : List.of();
    }

    // ---- 値 ----------------------------------------------------------------

    private List<Map<String, Object>> nodeVariables(Steps.Step step) {
        var out = new ArrayList<Map<String, Object>>();
        out.add(variable("#type", step.typeName(), "astType", 0));
        out.add(variable("#text", quote(slice(step.startCp(), step.endCp())), "text", 0));
        var start = positions.positionOf(step.startCp());
        var end = positions.positionOf(step.endCp());
        out.add(variable("#range", line(start.line()) + ":" + column(start.character())
            + "-" + line(end.line()) + ":" + column(end.character()), "range", 0));
        String documentation = Meta.documentation(AstWalk.ruleIdOf(step.node()));
        if (documentation != null) out.add(variable("#doc", documentation, "text", 0));
        for (var field : AstWalk.fieldsOf(step.node())) out.add(field(field.name(), field.value()));
        for (var extra : bridge.variables(step.node())) out.add(named(extra));
        return out;
    }

    private Map<String, Object> field(String name, Object value) {
        if (value instanceof java.util.Optional<?> optional)
            return optional.isEmpty() ? variable(name, "(none)", "optional", 0) : field(name, optional.get());
        if (value instanceof List<?> list) {
            if (list.isEmpty()) return variable(name, "[]", "list", 0);
            return variable(name, "List(" + list.size() + ")", "list", handle(() -> elements(list)));
        }
        if (AstWalk.isNode(value)) {
            var child = stepOf(value);
            return child == null ? variable(name, AstWalk.typeName(value), "astNode", 0)
                : variable(name, AstWalk.typeName(value), "astNode", handle(() -> nodeVariables(child)));
        }
        if (value == null) return variable(name, "null", null, 0);
        if (value instanceof String string) return variable(name, quote(string), "text", 0);
        return variable(name, String.valueOf(value), value.getClass().getSimpleName(), 0);
    }

    private List<Map<String, Object>> elements(List<?> list) {
        var out = new ArrayList<Map<String, Object>>();
        for (int i = 0; i < list.size(); i++) out.add(field("[" + i + "]", list.get(i)));
        return out;
    }

    /** その節点の位置までに見えている宣言（scope 観測を持つ文法だけ）。 */
    private List<Map<String, Object>> visibleSymbols(Steps.Step step) {
        var out = new ArrayList<Map<String, Object>>();
        if (result == null || result.scope() == null) return out;
        for (var declaration : result.scope().declarations()) {
            if (declaration.offsetCp() > step.startCp()) continue;
            var at = positions.positionOf(declaration.offsetCp());
            out.add(variable(declaration.name(), "declared at " + line(at.line()) + ":" + column(at.character()),
                "declaration", 0));
        }
        return out;
    }

    private Map<String, Object> named(EvaluatorBridge.NamedValue value) {
        var children = value.children();
        return variable(value.name(), value.value(), value.type(),
            children.isEmpty() ? 0 : handle(() -> children.stream().map(this::named).toList()));
    }

    private static Map<String, Object> variable(String name, String value, String type, int reference) {
        return Json.of("name", name, "value", truncate(value), "type", type, "variablesReference", reference);
    }

    private int handle(Supplier<List<Map<String, Object>>> contents) {
        handles.add(contents);
        return handles.size();
    }

    private Steps.Step stepOf(Object node) {
        for (var step : steps) if (step.node() == node) return step;
        return null;
    }

    // ---- 拡張点（案 b）------------------------------------------------------

    private Map<String, Object> evaluate(Map<String, Object> args) {
        String context = Json.text(args, "context");
        Integer frame = Json.integer(args, "frameId");
        var step = frame == null ? current() : stepAt(frame - 1);
        boolean watch = "watch".equals(context);
        if (watch && (current() == null || step == null || !Steps.chain(steps, cursor).contains(step)))
            throw new RequestFailed(Messages.DAP_WATCH_NEEDS_FRAME.in(locale));
        var answer = bridge.evaluate(Json.text(args, "expression"), step == null ? null : step.node(), context);
        if (answer.isEmpty())
            throw watch ? new RequestFailed(Messages.DAP_WATCH_UNSUPPORTED.in(locale))
                : unsupported("evaluate");
        var children = answer.get().children();
        return Json.of("result", truncate(answer.get().result()), "type", answer.get().type(), "variablesReference",
            children.isEmpty() ? 0 : handle(() -> children.stream().map(this::named).toList()));
    }

    private Map<String, Object> setVariable(Map<String, Object> args) {
        var step = current();
        var answer = bridge.setVariable(String.valueOf(Json.integer(args, "variablesReference", 0)),
            Json.text(args, "name"), Json.text(args, "value"), step == null ? null : step.node());
        if (answer.isEmpty()) throw unsupported("setVariable");
        return Json.of("value", truncate(answer.get().result()), "type", answer.get().type(), "variablesReference", 0);
    }

    private RequestFailed unsupported(String request) {
        return new RequestFailed(Messages.DAP_UNSUPPORTED.in(locale, request));
    }

    // ---- 小道具 ------------------------------------------------------------

    private Steps.Step current() { return stepAt(cursor); }

    private Steps.Step stepAt(int index) { return index < 0 || index >= steps.size() ? null : steps.get(index); }

    private int line(int zeroBased) { return linesStartAt1 ? zeroBased + 1 : zeroBased; }

    private int column(int zeroBased) { return columnsStartAt1 ? zeroBased + 1 : zeroBased; }

    private Map<String, Object> source() {
        Path name = Path.of(program).getFileName();
        return Json.of("name", name == null ? program : name.toString(), "path", program);
    }

    /** code point 半開区間の本文。 */
    private String slice(int startCp, int endCp) {
        int from = charIndex(Math.max(0, startCp));
        int to = charIndex(Math.max(0, endCp));
        return text.substring(from, Math.max(from, to));
    }

    /** code point 位置 → UTF-16 の char index（範囲外は末尾へ丸める）。 */
    private int charIndex(int offsetCp) {
        int index = 0;
        for (int remaining = offsetCp; remaining > 0 && index < text.length(); remaining--)
            index += Character.charCount(text.codePointAt(index));
        return Math.min(index, text.length());
    }

    private void output(String category, String message) {
        event("output", Json.of("category", category, "output", message));
    }

    private static String string(Object value) { return value == null ? "" : String.valueOf(value); }

    private static String quote(String value) { return "\"" + value.replace("\\", "\\\\").replace("\"", "\\\"") + "\""; }

    private static String truncate(String value) {
        if (value == null) return null;
        String flat = value.replace("\r\n", " ").replace('\n', ' ').replace('\r', ' ');
        return flat.length() <= VALUE_LIMIT ? flat : flat.substring(0, VALUE_LIMIT) + "...";
    }
}
