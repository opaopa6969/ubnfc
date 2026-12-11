    /** 候補 snapshot の解析か（#189）。 */
    public boolean snapshot;
    /** 規則の性質。{@code sole} は、規則の中の呼出しが 1 つだけのときにその深さから引く数（右結合の規則の左側）。 */
    public record MappedRule(String id, boolean candidate, boolean skip, int recovery, int sole, String name) {}
    public record MappedVisit(Trace trace, MappedRule rule, int depth) {}
    private record MappedCall(Trace trace, int depth, int above) {}
    /** 呼出し位置（#189）。中の規則の出現の深さを足した写しにする（Match は memo で共有されるので書き換えない）。 */
    public Match site(Match match, int depth) {
        if (!snapshot || match == null || match.traces().isEmpty()) return match;
        var traces = new ArrayList<Trace>(match.traces().size());
        for (Trace t : match.traces())
            traces.add(new Trace(t.rule(), t.expr(), t.start(), t.end(), t.children(), t.token(), t.id(), t.depth() + depth, t.nodes()));
        return traced(match, traces);
    }
    /** 規則の出現。範囲は、節点を作る規則では節点の範囲。 */
    private Match visited(Match match, int id, int start, int end, AstEvent made) {
        if (made != null) { start = made.start(); end = made.end(); }
        return traced(match, List.of(new Trace(null, null, start, end, match.traces(), null, id, 0, match.nodes())));
    }
    private static Match traced(Match match, List<Trace> traces) {
        return new Match(match.nodes(), match.local(), match.captures(), traces, match.start(), match.end(),
            match.mappingFailure(), match.recoveries(), match.items(), match.text(), match.values());
    }
    /** 候補の出現を preorder に並べる。 */
    public List<MappedVisit> mapped(Match match, MappedRule[] rules, MappedTree.Limits limits, ParseResult<?> syntax) {
        var found = new ArrayList<MappedVisit>();
        var stack = new java.util.ArrayDeque<MappedCall>();
        List<Trace> roots = match.traces();
        for (int i = roots.size() - 1; i >= 0; i--) stack.push(new MappedCall(roots.get(i), rules[roots.get(i).id()].recovery(), 0));
        int work = 0;
        while (!stack.isEmpty()) {
            MappedCall call = stack.pop();
            Trace trace = call.trace(); MappedRule rule = rules[trace.id()];
            if (rule.skip()) continue;
            if (call.depth() > 4096) throw mappedLimit("candidate depth", syntax);
            int above = call.above() + (rule.candidate() ? 1 : 0);
            if (work > limits.projectionWork() - above) throw mappedLimit("candidate projection work", syntax);
            work += above;
            if (rule.candidate()) {
                if (found.size() >= limits.candidates()) throw mappedLimit("candidate count", syntax);
                found.add(new MappedVisit(trace, rule, call.depth()));
            }
            List<Trace> children = trace.children();
            int sole = children.size() == 1 ? rule.sole() : 0;
            for (int i = children.size() - 1; i >= 0; i--) {
                Trace child = children.get(i);
                // 呼出し位置を持たない出現は、trivia の規則。
                if (child.depth() > 0)
                    stack.push(new MappedCall(child, call.depth() + child.depth() - sole + rules[child.id()].recovery(), above));
            }
        }
        if (found.isEmpty()) throw new MappedTree.Failure(MappedTree.Stage.MAP, "no mapped AST candidate", syntax, null);
        return found;
    }
    private static MappedTree.Failure mappedLimit(String what, ParseResult<?> syntax) {
        return new MappedTree.Failure(MappedTree.Stage.LIMIT, what + " exceeded", syntax, null);
    }
