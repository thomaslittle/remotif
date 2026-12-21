package com.gathin.tvhome.core.canvas;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonNull;
import com.google.gson.JsonObject;
import com.google.gson.JsonPrimitive;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/**
 * The expression language of canvas widgets (docs/designs.md "Canvas widgets"): numbers, strings,
 * booleans, null, JSON data, arithmetic, comparison, {@code && || !}, {@code a ? b : c}, member
 * access ({@code data.price}, {@code rows[2].name}) and a fixed function library. Parsed once, then
 * evaluated every frame against an {@link Env}. It has no loops, assignment, I/O or user functions,
 * so evaluating an expression always terminates in time proportional to its size.
 *
 * <p>Values are {@link Double}, {@link String}, {@link Boolean}, {@code null}, or a Gson
 * {@link JsonArray}/{@link JsonObject} for data that has not been indexed yet. Colours are strings
 * ({@code "#RRGGBB"}, {@code "#RRGGBBAA"} or a theme token), so {@code mixc}, {@code rgba} and
 * {@code hsl} return strings.
 *
 * <p>The grammar and function table are mirrored by {@code tvadb::canvas} in Rust, which validates a
 * design before it is applied; {@code schema/fixtures/canvas/expressions.json} is run by both.
 */
public abstract class Expr {
    /** Variable lookup for a frame. Unknown names return null. */
    public interface Env {
        Object get(String name);
    }

    /** A syntax or arity error, with the character offset in the source. */
    public static final class ParseException extends RuntimeException {
        public final int position;

        ParseException(String message, int position) {
            super(message + " (at " + position + ")");
            this.position = position;
        }
    }

    public abstract Object eval(Env env);

    /** Names of every identifier the expression reads (not member names, not function names). */
    public final List<String> identifiers = new ArrayList<>();

    /** Calls {@code clock}, whose result changes with the time even without a varying name. */
    public boolean readsClock;

    private static final int MAX_LENGTH = 2000;
    private static final int MAX_DEPTH = 48;

    public static Expr parse(String source) {
        if (source == null) throw new ParseException("empty expression", 0);
        if (source.length() > MAX_LENGTH) throw new ParseException("expression longer than " + MAX_LENGTH + " characters", 0);
        Parser p = new Parser(source);
        Expr e = p.expression(0);
        p.skip();
        if (p.pos < source.length()) throw new ParseException("unexpected '" + source.charAt(p.pos) + "'", p.pos);
        Expr folded = fold(e);
        folded.identifiers.addAll(p.names);
        folded.readsClock = p.clock;
        return folded;
    }

    // ---- value helpers ------------------------------------------------------------------------

    /** Normalizes a JSON value into the expression value space. */
    public static Object norm(JsonElement e) {
        if (e == null || e instanceof JsonNull) return null;
        if (e.isJsonPrimitive()) {
            JsonPrimitive p = e.getAsJsonPrimitive();
            if (p.isBoolean()) return p.getAsBoolean();
            if (p.isNumber()) return p.getAsDouble();
            return p.getAsString();
        }
        return e;
    }

    public static double num(Object v) {
        if (v instanceof Double d) return d.isNaN() || d.isInfinite() ? 0 : d;
        if (v instanceof Boolean b) return b ? 1 : 0;
        if (v instanceof String s) {
            try {
                double d = Double.parseDouble(s.trim());
                return Double.isNaN(d) || Double.isInfinite(d) ? 0 : d;
            } catch (NumberFormatException e) {
                return 0;
            }
        }
        return 0;
    }

    public static String str(Object v) {
        if (v == null) return "";
        if (v instanceof Double d) {
            if (d == Math.rint(d) && Math.abs(d) < 1e15) return Long.toString(d.longValue());
            String s = String.format(Locale.ROOT, "%.6f", d);
            int end = s.length();
            while (end > 0 && s.charAt(end - 1) == '0') end--;
            if (end > 0 && s.charAt(end - 1) == '.') end--;
            return s.substring(0, end);
        }
        if (v instanceof JsonElement) return v.toString();
        return v.toString();
    }

    public static boolean truthy(Object v) {
        if (v == null) return false;
        if (v instanceof Boolean b) return b;
        if (v instanceof Double d) return d != 0 && !d.isNaN();
        if (v instanceof String s) return !s.isEmpty();
        if (v instanceof JsonArray a) return a.size() > 0;
        if (v instanceof JsonObject o) return o.size() > 0;
        return true;
    }

    private static Object member(Object target, String name) {
        if (target instanceof JsonObject o) return norm(o.get(name));
        return null;
    }

    private static Object index(Object target, Object at) {
        if (target instanceof JsonArray a) {
            int i = (int) Math.floor(num(at));
            return i >= 0 && i < a.size() ? norm(a.get(i)) : null;
        }
        if (target instanceof JsonObject o) return norm(o.get(str(at)));
        if (target instanceof String s) {
            int i = (int) Math.floor(num(at));
            return i >= 0 && i < s.length() ? String.valueOf(s.charAt(i)) : null;
        }
        return null;
    }

    // ---- nodes --------------------------------------------------------------------------------

    private static final class Lit extends Expr {
        final Object value;

        Lit(Object value) {
            this.value = value;
        }

        @Override
        public Object eval(Env env) {
            return value;
        }
    }

    private static final class Var extends Expr {
        final String name;

        Var(String name) {
            this.name = name;
        }

        @Override
        public Object eval(Env env) {
            Object v = env.get(name);
            return v instanceof Integer i ? (Object) i.doubleValue() : v;
        }
    }

    private static final class Member extends Expr {
        final Expr target;
        final String name;

        Member(Expr target, String name) {
            this.target = target;
            this.name = name;
        }

        @Override
        public Object eval(Env env) {
            Object t = target.eval(env);
            if (t instanceof JsonArray a && name.equals("length")) return (double) a.size();
            if (t instanceof String s && name.equals("length")) return (double) s.length();
            return member(t, name);
        }
    }

    private static final class Index extends Expr {
        final Expr target, at;

        Index(Expr target, Expr at) {
            this.target = target;
            this.at = at;
        }

        @Override
        public Object eval(Env env) {
            return index(target.eval(env), at.eval(env));
        }
    }

    private static final class Unary extends Expr {
        final char op;
        final Expr a;

        Unary(char op, Expr a) {
            this.op = op;
            this.a = a;
        }

        @Override
        public Object eval(Env env) {
            Object v = a.eval(env);
            return op == '-' ? (Object) (-num(v)) : (Object) !truthy(v);
        }
    }

    private static final class Binary extends Expr {
        private static final List<String> OPS = List.of("&&", "||", "+", "-", "*", "/", "%", "==", "!=", "<", "<=", ">", ">=");
        /** Index into {@link #OPS}, resolved once so evaluation never compares strings. */
        final int op;
        final Expr a, b;

        Binary(String op, Expr a, Expr b) {
            this.op = OPS.indexOf(op);
            this.a = a;
            this.b = b;
        }

        @Override
        public Object eval(Env env) {
            if (op == 0) {
                Object l = a.eval(env);
                return truthy(l) ? b.eval(env) : l;
            }
            if (op == 1) {
                Object l = a.eval(env);
                return truthy(l) ? l : b.eval(env);
            }
            Object l = a.eval(env), r = b.eval(env);
            switch (op) {
                case 2:
                    if (l instanceof String || r instanceof String) return str(l) + str(r);
                    return num(l) + num(r);
                case 3: return num(l) - num(r);
                case 4: return num(l) * num(r);
                case 5: {
                    double d = num(r);
                    return d == 0 ? 0.0 : num(l) / d;
                }
                case 6: {
                    double d = num(r);
                    return d == 0 ? 0.0 : num(l) % d;
                }
                case 7: return equal(l, r);
                case 8: return !equal(l, r);
                case 9: return compare(l, r) < 0;
                case 10: return compare(l, r) <= 0;
                case 11: return compare(l, r) > 0;
                case 12: return compare(l, r) >= 0;
                default: return null;
            }
        }

        private static boolean equal(Object l, Object r) {
            if (l == null || r == null) return l == r;
            if (l instanceof String || r instanceof String) return str(l).equals(str(r));
            return num(l) == num(r);
        }

        private static int compare(Object l, Object r) {
            if (l instanceof String ls && r instanceof String rs) return ls.compareTo(rs);
            return Double.compare(num(l), num(r));
        }
    }

    private static final class Ternary extends Expr {
        final Expr c, a, b;

        Ternary(Expr c, Expr a, Expr b) {
            this.c = c;
            this.a = a;
            this.b = b;
        }

        @Override
        public Object eval(Env env) {
            return truthy(c.eval(env)) ? a.eval(env) : b.eval(env);
        }
    }

    private static final class Call extends Expr {
        final Functions.Fn fn;
        final Expr[] args;

        Call(Functions.Fn fn, Expr[] args) {
            this.fn = fn;
            this.args = args;
        }

        @Override
        public Object eval(Env env) {
            Object[] values = new Object[args.length];
            for (int i = 0; i < args.length; i++) values[i] = args[i].eval(env);
            return fn.apply(values);
        }
    }

    /**
     * Folds every subtree that reads no names into a literal ({@code 1432+324*xp} keeps only
     * {@code 324*xp} live). Functions are pure apart from {@code clock}, which is never folded.
     */
    private static Expr fold(Expr e) {
        if (e instanceof Binary b) {
            Expr l = fold(b.a), r = fold(b.b);
            Expr out = l == b.a && r == b.b ? b : new Binary(Binary.OPS.get(b.op), l, r);
            return l instanceof Lit && r instanceof Lit ? new Lit(out.eval(name -> null)) : out;
        }
        if (e instanceof Unary u) {
            Expr a = fold(u.a);
            Expr out = a == u.a ? u : new Unary(u.op, a);
            return a instanceof Lit ? new Lit(out.eval(name -> null)) : out;
        }
        if (e instanceof Ternary t) {
            Expr c = fold(t.c), a = fold(t.a), b = fold(t.b);
            if (c instanceof Lit lit) return truthy(lit.value) ? a : b;
            return c == t.c && a == t.a && b == t.b ? t : new Ternary(c, a, b);
        }
        if (e instanceof Call call) {
            boolean constant = !call.fn.name.equals("clock");
            Expr[] args = new Expr[call.args.length];
            for (int i = 0; i < args.length; i++) {
                args[i] = fold(call.args[i]);
                constant &= args[i] instanceof Lit;
            }
            Call out = new Call(call.fn, args);
            return constant ? new Lit(out.eval(name -> null)) : out;
        }
        if (e instanceof Member m) {
            Expr target = fold(m.target);
            return target == m.target ? m : new Member(target, m.name);
        }
        if (e instanceof Index i) {
            Expr target = fold(i.target), at = fold(i.at);
            return target == i.target && at == i.at ? i : new Index(target, at);
        }
        return e;
    }

    // ---- parser -------------------------------------------------------------------------------

    private static final class Parser {
        final String src;
        int pos;
        final List<String> names = new ArrayList<>();
        boolean clock;

        Parser(String src) {
            this.src = src;
        }

        void skip() {
            while (pos < src.length() && Character.isWhitespace(src.charAt(pos))) pos++;
        }

        boolean eat(String token) {
            skip();
            if (src.startsWith(token, pos)) {
                pos += token.length();
                return true;
            }
            return false;
        }

        Expr expression(int depth) {
            if (depth > MAX_DEPTH) throw new ParseException("expression nested too deeply", pos);
            Expr c = or(depth);
            if (eat("?")) {
                Expr a = expression(depth + 1);
                if (!eat(":")) throw new ParseException("expected ':' in conditional", pos);
                Expr b = expression(depth + 1);
                return new Ternary(c, a, b);
            }
            return c;
        }

        Expr or(int depth) {
            Expr l = and(depth);
            while (eat("||")) l = new Binary("||", l, and(depth));
            return l;
        }

        Expr and(int depth) {
            Expr l = comparison(depth);
            while (eat("&&")) l = new Binary("&&", l, comparison(depth));
            return l;
        }

        Expr comparison(int depth) {
            Expr l = additive(depth);
            skip();
            for (String op : new String[]{"==", "!=", "<=", ">=", "<", ">"}) {
                // "<" and ">" must not swallow the first half of "<=" or ">=".
                if (src.startsWith(op, pos)) {
                    pos += op.length();
                    return new Binary(op, l, additive(depth));
                }
            }
            return l;
        }

        Expr additive(int depth) {
            Expr l = multiplicative(depth);
            while (true) {
                skip();
                if (pos < src.length() && (src.charAt(pos) == '+' || src.charAt(pos) == '-')) {
                    String op = String.valueOf(src.charAt(pos++));
                    l = new Binary(op, l, multiplicative(depth));
                } else {
                    return l;
                }
            }
        }

        Expr multiplicative(int depth) {
            Expr l = unary(depth);
            while (true) {
                skip();
                if (pos < src.length() && "*/%".indexOf(src.charAt(pos)) >= 0) {
                    String op = String.valueOf(src.charAt(pos++));
                    l = new Binary(op, l, unary(depth));
                } else {
                    return l;
                }
            }
        }

        Expr unary(int depth) {
            if (depth > MAX_DEPTH) throw new ParseException("expression nested too deeply", pos);
            skip();
            if (pos < src.length() && (src.charAt(pos) == '-' || src.charAt(pos) == '!')) {
                // "!=" never starts a unary.
                char op = src.charAt(pos++);
                return new Unary(op, unary(depth + 1));
            }
            return postfix(depth);
        }

        Expr postfix(int depth) {
            Expr e = primary(depth);
            while (true) {
                skip();
                if (pos >= src.length()) return e;
                char c = src.charAt(pos);
                if (c == '.' && pos + 1 < src.length() && isIdentStart(src.charAt(pos + 1))) {
                    pos++;
                    e = new Member(e, identifier());
                } else if (c == '[') {
                    pos++;
                    Expr at = expression(depth + 1);
                    if (!eat("]")) throw new ParseException("expected ']'", pos);
                    e = new Index(e, at);
                } else {
                    return e;
                }
            }
        }

        Expr primary(int depth) {
            skip();
            if (pos >= src.length()) throw new ParseException("expression ends early", pos);
            char c = src.charAt(pos);
            if (c == '(') {
                pos++;
                Expr e = expression(depth + 1);
                if (!eat(")")) throw new ParseException("expected ')'", pos);
                return e;
            }
            if (Character.isDigit(c) || (c == '.' && pos + 1 < src.length() && Character.isDigit(src.charAt(pos + 1)))) {
                return number();
            }
            if (c == '\'' || c == '"') return string(c);
            if (isIdentStart(c)) {
                int start = pos;
                String name = identifier();
                switch (name) {
                    case "true": return new Lit(Boolean.TRUE);
                    case "false": return new Lit(Boolean.FALSE);
                    case "null": return new Lit(null);
                    default: break;
                }
                skip();
                if (pos < src.length() && src.charAt(pos) == '(') {
                    pos++;
                    List<Expr> args = new ArrayList<>();
                    skip();
                    if (!eat(")")) {
                        do {
                            args.add(expression(depth + 1));
                        } while (eat(","));
                        if (!eat(")")) throw new ParseException("expected ')' after arguments", pos);
                    }
                    Functions.Fn fn = Functions.get(name);
                    if (name.equals("clock")) clock = true;
                    if (fn == null) throw new ParseException("unknown function " + name, start);
                    if (args.size() < fn.min || args.size() > fn.max) {
                        throw new ParseException(name + " takes " + (fn.min == fn.max ? String.valueOf(fn.min) : fn.min + " to " + fn.max)
                                + " arguments, got " + args.size(), start);
                    }
                    return new Call(fn, args.toArray(new Expr[0]));
                }
                if (!names.contains(name)) names.add(name);
                return new Var(name);
            }
            throw new ParseException("unexpected '" + c + "'", pos);
        }

        Expr number() {
            int start = pos;
            while (pos < src.length() && (Character.isDigit(src.charAt(pos)) || src.charAt(pos) == '.')) pos++;
            if (pos < src.length() && (src.charAt(pos) == 'e' || src.charAt(pos) == 'E')) {
                int save = pos++;
                if (pos < src.length() && (src.charAt(pos) == '+' || src.charAt(pos) == '-')) pos++;
                if (pos < src.length() && Character.isDigit(src.charAt(pos))) {
                    while (pos < src.length() && Character.isDigit(src.charAt(pos))) pos++;
                } else {
                    pos = save;
                }
            }
            try {
                return new Lit(Double.parseDouble(src.substring(start, pos)));
            } catch (NumberFormatException e) {
                throw new ParseException("bad number", start);
            }
        }

        Expr string(char quote) {
            int start = pos++;
            StringBuilder out = new StringBuilder();
            while (pos < src.length() && src.charAt(pos) != quote) {
                char c = src.charAt(pos++);
                if (c == '\\' && pos < src.length()) {
                    char n = src.charAt(pos++);
                    out.append(n == 'n' ? '\n' : n == 't' ? '\t' : n);
                } else {
                    out.append(c);
                }
            }
            if (pos >= src.length()) throw new ParseException("unterminated string", start);
            pos++;
            return new Lit(out.toString());
        }

        boolean isIdentStart(char c) {
            return Character.isLetter(c) || c == '_';
        }

        String identifier() {
            int start = pos;
            while (pos < src.length() && (Character.isLetterOrDigit(src.charAt(pos)) || src.charAt(pos) == '_')) pos++;
            return src.substring(start, pos);
        }
    }
}
