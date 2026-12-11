    /** 直前の要求の候補 snapshot（#189）。後の解析のあとも変わらないことを見る。 */
    private static java.util.function.Supplier<Object> retained;
    private static MappedTree.Limits mappedLimits(Map<String, Object> options) {
        Map<String, Object> request = Json.object(options.get("mapped"));
        var limits = MappedTree.Limits.DEFAULT;
        int candidates = request.get("candidates") instanceof java.math.BigDecimal n ? n.intValueExact() : limits.candidates();
        int work = request.get("projectionWork") instanceof java.math.BigDecimal n ? n.intValueExact() : limits.projectionWork();
        return new MappedTree.Limits(candidates, work);
    }
    /** {@code options.mapped}: 候補の snapshot を {@code mapped} に出す。 */
    private static java.util.function.Supplier<Object> mapped(java.util.function.Supplier<MappedTree<?>> parse, Map<String, Object> options) {
        var names = Json.array(Json.object(options.get("mapped")).get("select"));
        MappedTree<?> tree;
        try { tree = parse.get(); }
        catch (MappedTree.Failure failure) {
            String stage = failure.stage().name().toLowerCase(java.util.Locale.ROOT);
            return () -> object("stage", stage);
        }
        return () -> mappedJson(tree, names);
    }
    private static <T> Object mappedJson(MappedTree<T> tree, List<?> names) {
        java.util.function.Function<String, Object> position = name -> {
            for (int i = 0; i < tree.candidates().size(); i++) if (tree.candidates().get(i) == tree.select(name)) return i;
            throw new IllegalStateException("own candidate");
        };
        return object("candidates", tree.candidates().stream().map(c -> object("name", c.name(), "depth", c.depth(),
                "span", List.of(c.span().start(), c.span().end()), "ast", Json.value(c.ast(), tree.nodeSpans()), "text", tree.sourceText(c.span()))).toList(),
            "default", position.apply(null),
            "select", names.stream().map(name -> position.apply((String) name)).toList());
    }
