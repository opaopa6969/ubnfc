    private Match adapterToken(Frame f, int start, int end, int textStart, int textEnd) {
        f.advance(end - start);
        return plain ? OK : new Match(List.of(), List.of(), List.of(), List.of(), start, end, false,
            List.of(), List.of(), textStart == start && end == textEnd ? null : source.substring(textStart, textEnd));
    }

    public Match customAdapter(Frame f, generated.api.TokenAdapter.Parser adapter, String failure,
                               String consumes, String label) {
        int start = f.position();
        if (f.invert) return error(f, label);
        int position = input.cpIndex(start);
        var result = adapter.parse(new generated.api.TokenAdapter.Context(
            source, source.substring(start), position, input.cpIndex(f.m), options.bindings()));
        int total = input.cpIndex(source.length());
        if (result instanceof generated.api.TokenAdapter.Projected projected) {
            int length = projected.length();
            if (projected.text() != null && length >= 0 && length <= total - position
                && (!"always".equals(consumes) || length > 0) && (!"never".equals(consumes) || length == 0)
                && 0 <= projected.start() && projected.start() <= projected.end() && projected.end() <= total) {
                int end = input.utf16Index(position + length);
                sourceToken(projected.text(), projected.start(), projected.end(), false, start, end);
                return adapterToken(f, start, end, start, end);
            }
            return error(f, "valid ADAPTER result");
        }
        if (result instanceof generated.api.TokenAdapter.Trimmed trimmed) {
            int length = trimmed.length(), value = trimmed.value();
            if (0 <= value && value <= length && length <= total - position
                && (!"always".equals(consumes) || length > 0) && (!"never".equals(consumes) || length == 0)) {
                int end = input.utf16Index(position + length);
                return adapterToken(f, start, end, start, input.utf16Index(position + value));
            }
            return error(f, "valid ADAPTER result");
        }
        if (result instanceof generated.api.TokenAdapter.Generated made) {
            if (made.text() != null && !"always".equals(consumes)) {
                sourceToken(made.text(), position, position, true, start, start);
                return adapterToken(f, start, start, start, start);
            }
            return error(f, "valid ADAPTER result");
        }
        int length = switch (result) {
            case generated.api.TokenAdapter.Match match -> match.length();
            case generated.api.TokenAdapter.Mismatch mismatch -> mismatch.offset();
            case null, default -> -1;
        };
        if (length >= 0 && length <= total - position) {
            int end = input.utf16Index(position + length);
            if (result instanceof generated.api.TokenAdapter.Match
                && (!"always".equals(consumes) || length > 0) && (!"never".equals(consumes) || length == 0)) {
                return adapterToken(f, start, end, start, end);
            }
            if (result instanceof generated.api.TokenAdapter.Mismatch mismatch && mismatch.expected() != null) {
                if ("may-consume".equals(failure) && length > 0) f.advance(end - start);
                fail(end, mismatch.expected());
                return null;
            }
        }
        return error(f, "valid ADAPTER result");
    }

    public Match stringAdapter(Frame f, String label) {
        int start = f.position(), quote = cp(start);
        if (quote != '\'' && quote != '"') return error(f, label);
        Match match = builtin(f, quote == '\'' ? "SingleQuoted" : "Quoted", null, label);
        if (match == null || quote == '\'' || plain) return match;
        return success(start, f.position());
    }

    public Match fenceAdapter(Frame f, int kind, String label) {
        int start = f.position();
        if (f.invert) return error(f, label);
        int end = adapterFenceEnd(start, kind);
        if (end < 0) return error(f, label);
        int textEnd = end;
        while (textEnd > start && source.charAt(textEnd - 1) <= 0x20) textEnd--;
        return adapterToken(f, start, end, start, textEnd);
    }

    private int adapterFenceEnd(int start, int kind) {
        if (start > 0 && !adapterEol(start - 1)) return -1;
        int p = start;
        while (p < source.length() && source.charAt(p) == '`') p++;
        int width = p - start;
        if (kind == 2 ? width < 4 : width != 3) return -1;
        if (kind != 1) {
            p = adapterIdentifierEnd(p);
            if (p < 0 || p == source.length() || source.charAt(p) != ':') return -1;
            p = adapterIdentifierEnd(p + 1);
            while (p >= 0 && p < source.length() && source.charAt(p) == '.') p = adapterIdentifierEnd(p + 1);
            if (p < 0) return -1;
        }
        if (p == source.length()) return kind == 2 ? -1 : p;
        if (!adapterEol(p)) return -1;
        p = adapterAfterLine(p);
        if (kind != 2) return p;
        while (p < source.length()) {
            if (adapterEol(p - 1) && source.charAt(p) == '`') {
                int begin = p;
                while (p < source.length() && source.charAt(p) == '`') p++;
                if (p - begin == width && (p == source.length() || adapterEol(p))) return adapterAfterLine(p);
            } else {
                p++;
            }
        }
        return -1;
    }

    private int adapterIdentifierEnd(int p) {
        if (!alphabet(cp(p)) && cp(p) != '_') return -1;
        p++;
        while (alphabet(cp(p)) || cp(p) == '_' || digit(p)) p++;
        return p;
    }

    private boolean adapterEol(int p) {
        return p < source.length() && (source.charAt(p) == '\r' || source.charAt(p) == '\n');
    }

    private int adapterAfterLine(int p) {
        if (p < source.length() && source.charAt(p) == '\r') p++;
        if (p < source.length() && source.charAt(p) == '\n') p++;
        return p;
    }
