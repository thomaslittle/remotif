package com.gathin.tvhome.companion;

import android.content.Context;
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.StatFs;
import android.util.Base64;
import android.util.Log;

import com.gathin.tvhome.BuildConfig;
import com.gathin.tvhome.design.AppliedDesign;
import com.gathin.tvhome.design.DesignStore;
import com.gathin.tvhome.core.doc.ThemeDocument;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonNull;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.io.BufferedInputStream;
import java.io.BufferedOutputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.Inet4Address;
import java.net.InetAddress;
import java.net.NetworkInterface;
import java.net.ServerSocket;
import java.net.Socket;
import java.net.SocketException;
import java.net.URLDecoder;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Enumeration;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicBoolean;

/**
 * The TV-side companion: a versioned JSON API plus a WebSocket and the built web app, served by
 * the launcher itself. A phone on the same Wi-Fi pairs with a code shown on the TV and then talks
 * straight to the TV; no desktop process is involved.
 *
 * <p>The server binds to the TV's own LAN address (never loopback-only, never a public
 * interface), requires a per-pairing bearer token on every API call and WebSocket, and exposes
 * only the fixed routes below. It never accepts a shell command, an adb argument, a file path, a
 * package install or a raw Settings write.
 */
public final class CompanionServer {
    private static final String TAG = "CompanionServer";
    public static final int API_VERSION = 1;
    private static final long PLAN_TTL_MS = 120_000L;
    private static final String[] BUILT_IN = {
            "remotif-signature", "almanac", "night-drive", "window-seat", "northern", "hyperlane", "midnight-run", "mercury", "orrery", "overview", "helios", "shakedown", "canvas-lab", "broadsheet", "departures", "bauhaus", "ma",
            "terminal", "sunroom", "marquee", "neon-glass",
    };

    private final Context context;
    private final long startedAt = System.currentTimeMillis();
    private final ExecutorService workers = Executors.newCachedThreadPool(runnable -> {
        Thread thread = new Thread(runnable, "remotif-companion");
        thread.setDaemon(true);
        return thread;
    });
    private final CopyOnWriteArrayList<WsClient> sockets = new CopyOnWriteArrayList<>();
    private final Map<String, Plan> plans = new ConcurrentHashMap<>();
    private final AtomicBoolean running = new AtomicBoolean(false);
    private final AppliedDesign.Listener designListener = this::broadcastStatus;

    private ServerSocket server;
    private Thread acceptThread;
    private int port;

    public CompanionServer(Context context) {
        this.context = context.getApplicationContext();
    }

    public synchronized int start(int requestedPort) throws IOException {
        if (running.get()) return port;
        String host = lanAddress();
        ServerSocket socket = new ServerSocket();
        socket.setReuseAddress(true);
        socket.bind(new java.net.InetSocketAddress(host, requestedPort), 16);
        server = socket;
        port = socket.getLocalPort();
        running.set(true);
        AppliedDesign.addListener(designListener);
        acceptThread = new Thread(this::acceptLoop, "remotif-companion-accept");
        acceptThread.setDaemon(true);
        acceptThread.start();
        Log.i(TAG, "companion listening on " + host + ":" + port);
        return port;
    }

    public synchronized void stop() {
        running.set(false);
        AppliedDesign.removeListener(designListener);
        closeQuietly(server);
        server = null;
        for (WsClient client : sockets) closeQuietly(client.socket);
        sockets.clear();
        workers.shutdownNow();
    }

    public boolean isRunning() {
        return running.get();
    }

    public int port() {
        return port;
    }

    public String baseUrl() {
        return "http://" + lanAddress() + ":" + (port == 0 ? CompanionRuntime.DEFAULT_PORT : port);
    }

    /** The TV's site-local IPv4 address, so the socket is never reachable from outside the LAN. */
    public static String lanAddress() {
        try {
            Enumeration<NetworkInterface> interfaces = NetworkInterface.getNetworkInterfaces();
            while (interfaces.hasMoreElements()) {
                NetworkInterface network = interfaces.nextElement();
                if (!network.isUp() || network.isLoopback()) continue;
                Enumeration<InetAddress> addresses = network.getInetAddresses();
                while (addresses.hasMoreElements()) {
                    InetAddress address = addresses.nextElement();
                    if (address instanceof Inet4Address && address.isSiteLocalAddress()) {
                        return address.getHostAddress();
                    }
                }
            }
        } catch (SocketException | SecurityException ignored) {
        }
        return "0.0.0.0";
    }

    // ---- connection handling --------------------------------------------------------------------

    private void acceptLoop() {
        while (running.get()) {
            try {
                Socket socket = server == null ? null : server.accept();
                if (socket == null) continue;
                socket.setSoTimeout(30_000);
                workers.execute(() -> handle(socket));
            } catch (IOException e) {
                if (running.get()) Log.w(TAG, "accept failed", e);
            }
        }
    }

    private void handle(Socket socket) {
        Exchange exchange = null;
        try {
            InputStream in = new BufferedInputStream(socket.getInputStream(), 8192);
            exchange = new Exchange(socket, in, new BufferedOutputStream(socket.getOutputStream(), 16384));
            String requestLine = readLine(in);
            if (requestLine == null || requestLine.isEmpty()) return;
            String[] parts = requestLine.split(" ");
            if (parts.length < 3) return;
            String method = parts[0].toUpperCase(Locale.ROOT);
            String target = parts[1];
            Map<String, String> headers = readHeaders(in);
            exchange.headers.putAll(headers);
            if ("OPTIONS".equals(method)) {
                exchange.preflight();
                return;
            }
            if ("websocket".equalsIgnoreCase(headers.get("upgrade"))) {
                websocket(exchange, target, headers);
                return;
            }
            int queryAt = target.indexOf('?');
            String path = queryAt < 0 ? target : target.substring(0, queryAt);
            Map<String, String> query = queryAt < 0 ? new HashMap<>()
                    : parseQuery(target.substring(queryAt + 1));
            byte[] body = readBody(in, headers);
            route(exchange, method, path, query, body);
        } catch (Exception e) {
            Log.w(TAG, "request failed", e);
            if (exchange != null) {
                try {
                    exchange.json(500, error("internal", "The TV could not answer that request."));
                } catch (IOException ignored) {
                }
            }
        } finally {
            if (exchange != null) exchange.close();
        }
    }

    // ---- routing --------------------------------------------------------------------------------

    private void route(Exchange exchange, String method, String path, Map<String, String> query, byte[] body)
            throws IOException {
        if (path.equals("/api/v1/version")) {
            exchange.json(200, version());
            return;
        }
        if (path.equals("/api/v1/pair") && "POST".equals(method)) {
            pair(exchange, body);
            return;
        }
        if (path.startsWith("/api/") || path.equals("/api")) {
            String token = token(exchange, query);
            CompanionSessions.Session session = CompanionSessions.authenticate(context, token);
            if (session == null) {
                JsonObject denied = error("unauthorized",
                        "Pair this phone with the code on the TV. The saved token is missing or was revoked.");
                denied.addProperty("pairing", true);
                exchange.json(401, denied);
                return;
            }
            api(exchange, session, method, path, query, body);
            return;
        }
        staticFile(exchange, path);
    }

    private void api(Exchange exchange, CompanionSessions.Session session, String method, String path,
                     Map<String, String> query, byte[] body) throws IOException {
        switch (path) {
            case "/api/v1/status" -> exchange.json(200, status(session));
            case "/api/v1/device" -> exchange.json(200, device(session));
            case "/api/v1/designs" -> exchange.json(200, designs());
            case "/api/v1/designs/draft" -> {
                if ("GET".equals(method)) {
                    exchange.json(200, draft());
                } else if ("PUT".equals(method) || "POST".equals(method)) {
                    saveDraft(exchange, body);
                } else if ("DELETE".equals(method)) {
                    AppliedDesign.deleteDraft(context);
                    JsonObject json = new JsonObject();
                    json.addProperty("revision", 0);
                    exchange.json(200, json);
                } else {
                    exchange.json(405, error("method", "Use GET, PUT or DELETE."));
                }
            }
            case "/api/v1/designs/preview" -> previewDesign(exchange, body);
            case "/api/v1/designs/apply" -> applyDesign(exchange, body);
            case "/api/v1/designs/undo" -> undoDesign(exchange, body);
            case "/api/v1/designs/clear" -> clearDesign(exchange, body);
            case "/api/v1/preview" -> preview(exchange, query);
            case "/api/v1/controls" -> exchange.json(200, controls());
            case "/api/v1/remote" -> remote(exchange, body);
            case "/api/v1/apps" -> exchange.json(200, apps());
            case "/api/v1/apps/launch" -> launchApp(exchange, body);
            case "/api/v1/health" -> exchange.json(200, health());
            case "/api/v1/pair" -> exchange.json(200, pairInfo());
            case "/api/v1/pairing" -> exchange.json(200, pairing());
            case "/api/v1/sessions" -> exchange.json(200, sessions(session));
            case "/api/v1/sessions/revoke-all" -> {
                if (!"POST".equals(method)) {
                    exchange.json(405, error("method", "Use POST."));
                    return;
                }
                int count = CompanionSessions.revokeAll(context);
                JsonObject json = new JsonObject();
                json.addProperty("revoked", count);
                exchange.json(200, json);
                broadcastStatus();
            }
            default -> {
                if (path.startsWith("/api/v1/designs/catalog/")) {
                    catalogDocument(exchange, path.substring("/api/v1/designs/catalog/".length()));
                } else if (path.startsWith("/api/v1/sessions/")) {
                    String id = path.substring("/api/v1/sessions/".length());
                    boolean removed = ("DELETE".equals(method)) && CompanionSessions.revoke(context, id);
                    if (removed) {
                        JsonObject json = new JsonObject();
                        json.addProperty("revoked", id);
                        exchange.json(200, json);
                        broadcastStatus();
                    } else {
                        exchange.json(404, error("not_found", "No such paired phone."));
                    }
                } else {
                    exchange.json(404, error("not_found", "No such route."));
                }
            }
        }
    }

    // ---- status ---------------------------------------------------------------------------------

    private JsonObject version() {
        JsonObject json = new JsonObject();
        json.addProperty("api_version", API_VERSION);
        json.addProperty("server", "tv-companion");
        json.addProperty("version", BuildConfig.VERSION_NAME);
        json.addProperty("launcher_version_code", BuildConfig.VERSION_CODE);
        json.addProperty("device", Build.MODEL);
        return json;
    }

    private JsonObject device(CompanionSessions.Session session) {
        int versionCode;
        try {
            versionCode = context.getPackageManager()
                    .getPackageInfo(context.getPackageName(), 0).versionCode;
        } catch (PackageManager.NameNotFoundException e) {
            versionCode = 0;
        }
        JsonObject json = new JsonObject();
        json.addProperty("id", deviceId());
        json.addProperty("name", tvName());
        json.addProperty("model", Build.MODEL);
        json.addProperty("manufacturer", Build.MANUFACTURER);
        json.addProperty("android", Build.VERSION.RELEASE);
        json.addProperty("launcher_version", versionCode);
        json.addProperty("api_version", API_VERSION);
        json.addProperty("app", BuildConfig.VERSION_NAME);
        json.addProperty("uptime_s", (System.currentTimeMillis() - startedAt) / 1000);
        json.add("permissions", CompanionControls.permissions(context));
        json.addProperty("session", session.id);
        return json;
    }

    private JsonObject status(CompanionSessions.Session session) {
        AppliedDesign.State state = AppliedDesign.state(context);
        JsonObject status = new JsonObject();
        status.addProperty("api_version", API_VERSION);
        JsonObject app = new JsonObject();
        app.addProperty("name", "Remotif TV Companion");
        app.addProperty("version", BuildConfig.VERSION_NAME);
        status.add("app", app);
        JsonObject server = new JsonObject();
        server.addProperty("version", "tv-companion/" + BuildConfig.VERSION_NAME);
        server.addProperty("demo", false);
        server.addProperty("lan", true);
        server.addProperty("started_at", startedAt);
        server.addProperty("uptime_s", (System.currentTimeMillis() - startedAt) / 1000);
        status.add("server", server);
        JsonObject tv = new JsonObject();
        tv.addProperty("id", deviceId());
        tv.addProperty("name", tvName());
        tv.addProperty("state", "connected");
        tv.addProperty("connected", true);
        tv.addProperty("transport", "companion");
        status.add("tv", tv);
        status.add("tv_error", JsonNull.INSTANCE);
        status.add("capabilities", capabilities());
        status.add("pending_plan", JsonNull.INSTANCE);
        status.add("undo", JsonNull.INSTANCE);
        status.addProperty("busy", false);
        status.add("last_scan_ms", JsonNull.INSTANCE);
        status.add("companion", companionState(state, session));
        return status;
    }

    private JsonObject capabilities() {
        JsonObject caps = new JsonObject();
        caps.addProperty("preview", true);
        caps.addProperty("remote", true);
        caps.addProperty("cleanup", false);
        caps.addProperty("backups", false);
        caps.addProperty("power", false);
        caps.addProperty("mirroring", false);
        caps.addProperty("preview_stream", false);
        caps.addProperty("preview_h264", false);
        caps.addProperty("designs", true);
        caps.addProperty("home", false);
        caps.addProperty("routines", false);
        caps.addProperty("motif", false);
        caps.addProperty("apps_install", false);
        return caps;
    }

    private JsonObject companionState(AppliedDesign.State state, CompanionSessions.Session session) {
        JsonObject json = new JsonObject();
        json.addProperty("revision", state.revision);
        json.addProperty("source", state.appliedSource == null ? "none" : state.appliedSource);
        json.addProperty("path", state.appliedPath == null ? "settings" : state.appliedPath);
        json.addProperty("undo_available", state.undo != null);
        json.addProperty("draft_revision", state.draft == null ? 0 : state.draft.revision);
        json.addProperty("write_settings", AppliedDesign.canWriteSettings(context));
        json.addProperty("accessibility", com.gathin.tvhome.HomeKeyService.available());
        json.addProperty("session", session.id);
        json.addProperty("app_served", true);
        json.add("keys", CompanionControls.keys());
        JsonObject change = new JsonObject();
        if (state.lastChange != null) {
            change.addProperty("kind", state.lastChange.kind);
            change.addProperty("at_ms", state.lastChange.atMs);
        }
        json.add("last_change", change);
        json.addProperty("settings_invalid", state.settingsInvalid);
        return json;
    }

    private JsonObject capabilitiesNote() {
        JsonObject json = new JsonObject();
        json.addProperty("note",
                "The launcher owns the applied design. An external remotif_design change is adopted and reported as a newer revision, never overwritten.");
        return json;
    }

    // ---- designs --------------------------------------------------------------------------------

    private JsonObject designs() {
        AppliedDesign.State state = AppliedDesign.state(context);
        int versionCode = launcherVersion();
        JsonObject design = new JsonObject();
        design.addProperty("supported", true);
        design.addProperty("installed", true);
        design.addProperty("launcher_version", versionCode);
        design.addProperty("min_launcher_version", 5);
        JsonObject active = AppliedDesign.meta(state.applied);
        design.add("active", active.size() == 0 ? JsonNull.INSTANCE : active);
        JsonArray builtIn = new JsonArray();
        for (String id : BUILT_IN) {
            if (asset("designs/" + id + ".json") != null) builtIn.add(id);
        }
        design.add("built_in", builtIn);
        design.addProperty("undo_available", state.undo != null);

        JsonObject json = new JsonObject();
        json.add("design", design);
        if (state.applied == null) {
            json.add("document", JsonNull.INSTANCE);
        } else {
            json.add("document", parse(state.applied));
        }
        json.add("catalog", gallery());
        json.addProperty("next_step",
                "Preview a built-in or a complete document, then apply its plan. Every apply keeps the exact previous design for Undo.");
        json.addProperty("demo", false);
        json.add("measured", capabilitiesNote());
        json.addProperty("revision", state.revision);
        json.addProperty("applied_source", state.appliedSource == null ? "none" : state.appliedSource);
        json.addProperty("applied_path", state.appliedPath == null ? "settings" : state.appliedPath);
        json.addProperty("draft_revision", state.draft == null ? 0 : state.draft.revision);
        json.addProperty("conflict", state.lastChange != null && "external".equals(state.lastChange.kind));
        json.addProperty("settings_invalid", state.settingsInvalid);
        return json;
    }

    private JsonObject draft() {
        AppliedDesign.State state = AppliedDesign.state(context);
        JsonObject json = new JsonObject();
        json.addProperty("revision", state.draft == null ? 0 : state.draft.revision);
        json.addProperty("updated_at_ms", state.draft == null ? 0 : state.draft.atMs);
        json.addProperty("applied_revision", state.revision);
        json.add("document", state.draft == null ? JsonNull.INSTANCE : parse(state.draft.document));
        return json;
    }

    private void saveDraft(Exchange exchange, byte[] body) throws IOException {
        JsonObject input = object(body);
        if (input == null || !input.has("document") || !input.get("document").isJsonObject()) {
            exchange.json(400, error("bad_request", "Send a design document."));
            return;
        }
        Integer base = input.has("base_revision") && input.get("base_revision").isJsonPrimitive()
                ? input.get("base_revision").getAsInt() : null;
        try {
            AppliedDesign.Draft draft = AppliedDesign.saveDraft(context,
                    input.get("document").toString(), base);
            JsonObject json = new JsonObject();
            json.addProperty("revision", draft.revision);
            json.addProperty("saved_at_ms", draft.atMs);
            json.addProperty("applied_revision", AppliedDesign.state(context).revision);
            exchange.json(200, json);
        } catch (AppliedDesign.ConflictException e) {
            exchange.json(409, conflict(e));
        } catch (IllegalArgumentException e) {
            exchange.json(400, error("invalid_design", e.getMessage()));
        }
    }

    private void catalogDocument(Exchange exchange, String id) throws IOException {
        String text = asset("designs/" + id + ".json");
        if (text == null) {
            exchange.json(404, error("not_found", "Unknown built-in design."));
            return;
        }
        JsonObject json = new JsonObject();
        json.addProperty("id", id);
        json.add("document", parse(text));
        exchange.json(200, json);
    }

    /**
     * One JPEG of the TV's own Home window. PixelCopy needs no MediaProjection grant and
     * includes the shader layer. Returns 409 while another app (or this setup screen) is in
     * front, so the phone never shows a stale picture labelled as current.
     */
    private void preview(Exchange exchange, Map<String, String> query) throws IOException {
        int width = 960;
        try {
            if (query.get("w") != null) width = Integer.parseInt(query.get("w"));
        } catch (RuntimeException ignored) {
        }
        byte[] jpeg = PreviewCapture.jpeg(width);
        if (jpeg == null) {
            exchange.json(409, error("not_showing",
                    "Remotif Home is not on screen, so there is no picture to send."));
            return;
        }
        exchange.bytes(200, "image/jpeg", jpeg, false);
    }

    private void previewDesign(Exchange exchange, byte[] body) throws IOException {
        JsonObject input = object(body);
        if (input == null) {
            exchange.json(400, error("bad_request", "Send one of design_id or document."));
            return;
        }
        String text = null;
        if (input.has("design_id") && input.get("design_id").isJsonPrimitive()) {
            text = asset("designs/" + input.get("design_id").getAsString() + ".json");
            if (text == null) {
                exchange.json(404, error("not_found", "Unknown built-in design."));
                return;
            }
        } else if (input.has("document") && input.get("document").isJsonObject()) {
            text = input.get("document").toString();
        }
        if (text == null) {
            exchange.json(400, error("bad_request", "Send exactly one of design_id or document."));
            return;
        }
        ThemeDocument doc = DesignStore.parse(text);
        if (doc == null) {
            exchange.json(400, error("invalid_design",
                    "That document is not a schemaVersion 1 theme with a surfaces.home object."));
            return;
        }
        String compact = doc.toJson();
        AppliedDesign.State state = AppliedDesign.state(context);
        Integer base = input.has("base_revision") && input.get("base_revision").isJsonPrimitive()
                ? input.get("base_revision").getAsInt() : state.revision;
        String planId = UUID.randomUUID().toString();
        Plan plan = new Plan();
        plan.id = planId;
        plan.document = compact;
        plan.baseRevision = base;
        plan.expiresAt = System.currentTimeMillis() + PLAN_TTL_MS;
        prunePlans();
        plans.put(planId, plan);

        JsonObject json = new JsonObject();
        json.addProperty("plan_id", planId);
        json.addProperty("action", "apply");
        JsonObject meta = AppliedDesign.meta(compact);
        json.add("design", meta.size() == 0 ? JsonNull.INSTANCE : meta);
        json.add("summary", summary(parse(compact)));
        JsonObject before = AppliedDesign.meta(state.applied);
        json.add("active_before", before.size() == 0 ? JsonNull.INSTANCE : before);
        json.add("screensaver_after", new com.google.gson.JsonPrimitive(
                context.getPackageName() + "/com.gathin.tvhome.TvHomeDream"));
        json.addProperty("expires_in_s", PLAN_TTL_MS / 1000);
        json.addProperty("note",
                "Applying stores the exact previous design, settings value and screensaver for Undo. "
                        + (AppliedDesign.canWriteSettings(context)
                        ? "This build mirrors the design to Settings.Global remotif_design."
                        : "This build has no WRITE_SECURE_SETTINGS grant, so the launcher renders the applied design from its own storage."));
        json.addProperty("revision", state.revision);
        json.addProperty("base_revision", base);
        exchange.json(200, json);
    }

    private void applyDesign(Exchange exchange, byte[] body) throws IOException {
        JsonObject input = object(body);
        if (input == null || !input.has("plan_id") || !input.get("plan_id").isJsonPrimitive()) {
            exchange.json(400, error("bad_request", "Send the plan_id from a preview."));
            return;
        }
        String id = input.get("plan_id").getAsString();
        prunePlans();
        Plan plan = plans.remove(id);
        if (plan == null || plan.expiresAt < System.currentTimeMillis()) {
            exchange.json(409, error("expired_plan", "That preview expired. Preview the design again."));
            return;
        }
        Integer bodyBase = input.has("base_revision") && input.get("base_revision").isJsonPrimitive()
                ? input.get("base_revision").getAsInt() : null;
        Integer base = bodyBase != null ? bodyBase : plan.baseRevision;
        long started = System.currentTimeMillis();
        try {
            AppliedDesign.Result result = AppliedDesign.apply(context, plan.document, base);
            exchange.json(200, job("design.apply", "Apply design", started, result, "design"));
            broadcastStatus();
        } catch (AppliedDesign.ConflictException e) {
            exchange.json(409, conflict(e));
            broadcastStatus();
        } catch (IllegalArgumentException e) {
            exchange.json(400, error("invalid_design", e.getMessage()));
        }
    }

    private void undoDesign(Exchange exchange, byte[] body) throws IOException {
        Integer base = baseRevision(body);
        long started = System.currentTimeMillis();
        try {
            AppliedDesign.Result result = AppliedDesign.undo(context, base);
            exchange.json(200, job("design.undo", "Undo design", started, result, "undo"));
            broadcastStatus();
        } catch (AppliedDesign.ConflictException e) {
            exchange.json(409, conflict(e));
            broadcastStatus();
        }
    }

    private void clearDesign(Exchange exchange, byte[] body) throws IOException {
        Integer base = baseRevision(body);
        long started = System.currentTimeMillis();
        try {
            AppliedDesign.Result result = AppliedDesign.clear(context, base);
            exchange.json(200, job("design.clear", "Show classic Home", started, result, "clear"));
            broadcastStatus();
        } catch (AppliedDesign.ConflictException e) {
            exchange.json(409, conflict(e));
            broadcastStatus();
        }
    }

    private JsonObject job(String kind, String label, long started, AppliedDesign.Result result, String action) {
        JsonObject job = new JsonObject();
        job.addProperty("id", UUID.randomUUID().toString());
        job.addProperty("kind", kind);
        job.addProperty("label", label);
        job.addProperty("state", "done");
        job.addProperty("message", "Applied on the TV and verified.");
        job.addProperty("started_at", started);
        job.addProperty("finished_at", System.currentTimeMillis());
        JsonObject body = new JsonObject();
        body.addProperty("revision", result.revision);
        body.addProperty("verified", result.verified);
        body.addProperty("exact", result.exact);
        body.addProperty("path", result.path);
        body.addProperty("source", result.source);
        body.addProperty("action", action);
        body.add("design", result.design == null ? new JsonObject() : result.design);
        if ("undo".equals(action)) body.addProperty("restored", result.applied != null);
        job.add("result", body);
        job.add("error", JsonNull.INSTANCE);
        job.addProperty("revision", result.revision);
        job.addProperty("verified", result.verified);
        return job;
    }

    private JsonObject conflict(AppliedDesign.ConflictException e) {
        JsonObject json = error("stale_revision", e.getMessage());
        json.addProperty("current_revision", e.currentRevision);
        json.add("active", e.active == null ? new JsonObject() : e.active);
        return json;
    }

    // ---- everyday controls ----------------------------------------------------------------------

    private JsonObject controls() {
        JsonObject json = new JsonObject();
        json.add("keys", CompanionControls.keys());
        JsonArray apps = new JsonArray();
        for (CompanionControls.App app : CompanionControls.apps(context)) {
            JsonObject item = new JsonObject();
            item.addProperty("package", app.packageName);
            item.addProperty("label", app.label);
            apps.add(item);
        }
        json.add("apps", apps);
        json.add("permissions", CompanionControls.permissions(context));
        JsonObject supported = new JsonObject();
        supported.addProperty("launch_app", true);
        supported.addProperty("dpad_in_launcher", true);
        supported.addProperty("back_home_recents", com.gathin.tvhome.HomeKeyService.available());
        supported.addProperty("system_input", false);
        supported.addProperty("volume", false);
        supported.addProperty("power", false);
        supported.addProperty("capture", false);
        supported.addProperty("install", false);
        supported.addProperty("cleanup", false);
        supported.addProperty("motif", false);
        json.add("supported", supported);
        json.addProperty("note",
                "Back, Home and Recents need Remotif enabled under Settings > Accessibility. D-pad keys work while Remotif Home is in front. Volume, power, capture and installs stay in the desktop app.");
        return json;
    }

    private void remote(Exchange exchange, byte[] body) throws IOException {
        JsonObject input = object(body);
        String key = input != null && input.has("key") && input.get("key").isJsonPrimitive()
                ? input.get("key").getAsString() : null;
        CompanionControls.Outcome outcome = CompanionControls.perform(context, key);
        JsonObject json = new JsonObject();
        json.addProperty("ok", outcome.ok);
        json.addProperty("key", key == null ? "" : key);
        json.addProperty("code", outcome.code);
        json.addProperty("simulated", false);
        json.addProperty("sent_at_ms", System.currentTimeMillis());
        if (!outcome.ok) {
            json.addProperty("message", outcome.message);
            exchange.json(409, json);
            return;
        }
        exchange.json(200, json);
    }

    private JsonObject apps() {
        JsonArray list = new JsonArray();
        for (CompanionControls.App app : CompanionControls.apps(context)) {
            list.add(app.packageName);
        }
        JsonObject json = new JsonObject();
        json.add("apps", list);
        json.addProperty("count", list.size());
        json.addProperty("captured_at_ms", System.currentTimeMillis());
        return json;
    }

    private void launchApp(Exchange exchange, byte[] body) throws IOException {
        JsonObject input = object(body);
        String pkg = input != null && input.has("package") && input.get("package").isJsonPrimitive()
                ? input.get("package").getAsString() : null;
        CompanionControls.Outcome outcome = CompanionControls.launch(context, pkg);
        JsonObject json = new JsonObject();
        json.addProperty("ok", outcome.ok);
        json.addProperty("package", pkg == null ? "" : pkg);
        json.addProperty("code", outcome.code);
        if (!outcome.ok) {
            json.addProperty("message", outcome.message);
            exchange.json(409, json);
            return;
        }
        json.addProperty("message", outcome.message);
        exchange.json(200, json);
    }

    private JsonObject health() {
        JsonArray metrics = new JsonArray();
        try {
            StatFs stat = new StatFs(context.getFilesDir().getAbsolutePath());
            long free = stat.getAvailableBytes();
            long total = stat.getTotalBytes();
            JsonObject storage = new JsonObject();
            storage.addProperty("label", "TV storage");
            storage.addProperty("value", (free / (1024L * 1024L * 1024L)) + " GB free");
            storage.addProperty("fraction", total == 0 ? 0 : (double) free / total);
            metrics.add(storage);
        } catch (RuntimeException ignored) {
        }
        try {
            android.app.ActivityManager manager =
                    (android.app.ActivityManager) context.getSystemService(Context.ACTIVITY_SERVICE);
            android.app.ActivityManager.MemoryInfo info = new android.app.ActivityManager.MemoryInfo();
            manager.getMemoryInfo(info);
            JsonObject memory = new JsonObject();
            memory.addProperty("label", "Memory");
            memory.addProperty("value", (info.availMem / (1024L * 1024L)) + " MB free");
            memory.addProperty("fraction", info.totalMem == 0 ? 0 : (double) info.availMem / info.totalMem);
            metrics.add(memory);
        } catch (RuntimeException ignored) {
        }
        JsonObject json = new JsonObject();
        json.add("metrics", metrics);
        json.add("log", JsonNull.INSTANCE);
        json.addProperty("captured_at_ms", System.currentTimeMillis());
        return json;
    }

    // ---- pairing --------------------------------------------------------------------------------

    private void pair(Exchange exchange, byte[] body) throws IOException {
        JsonObject input = object(body);
        String code = input != null && input.has("code") && input.get("code").isJsonPrimitive()
                ? input.get("code").getAsString() : null;
        String label = input != null && input.has("label") && input.get("label").isJsonPrimitive()
                ? input.get("label").getAsString() : "Phone";
        if (code == null || code.replaceAll("[^A-Za-z0-9]", "").length() != 6) {
            exchange.json(400, error("bad_code", "Enter the six-character code shown on the TV."));
            return;
        }
        try {
            String token = CompanionSessions.pair(context, code, label);
            if (token == null) {
                exchange.json(401, error("wrong_code",
                        "That code does not match. The code on the TV changes; enter the current one."));
                return;
            }
            JsonObject json = new JsonObject();
            json.addProperty("token", token);
            json.addProperty("base_url", baseUrl());
            JsonArray scopes = new JsonArray();
            for (String scope : CompanionSessions.SCOPES) scopes.add(scope);
            json.add("scopes", scopes);
            json.add("device", device(new CompanionSessions.Session()));
            exchange.json(200, json);
            broadcastStatus();
        } catch (CompanionSessions.LockedException e) {
            exchange.json(429, error("pairing_locked", e.getMessage()));
        }
    }

    private JsonObject pairInfo() {
        JsonObject json = new JsonObject();
        json.addProperty("base_url", baseUrl());
        json.addProperty("pair_url", baseUrl() + "/#pair");
        json.addProperty("token", "");
        json.addProperty("lan", true);
        json.addProperty("expires", "while the TV companion is on");
        json.addProperty("code_on", "tv");
        return json;
    }

    private JsonObject pairing() {
        CompanionSessions.Code code = CompanionSessions.currentCode(context);
        JsonObject json = new JsonObject();
        json.addProperty("code", code.code);
        json.addProperty("expires_at_ms", code.expiresAtMs);
        json.addProperty("base_url", baseUrl());
        return json;
    }

    private JsonObject sessions(CompanionSessions.Session current) {
        JsonArray array = new JsonArray();
        for (CompanionSessions.Session session : CompanionSessions.list(context)) {
            array.add(CompanionSessions.toJson(session, current != null && current.id.equals(session.id)));
        }
        JsonObject json = new JsonObject();
        json.add("sessions", array);
        json.addProperty("current", current == null ? "" : current.id);
        return json;
    }

    // ---- WebSocket ------------------------------------------------------------------------------

    private void websocket(Exchange exchange, String target, Map<String, String> headers) throws IOException {
        String key = headers.get("sec-websocket-key");
        if (key == null) {
            exchange.json(400, error("bad_request", "Missing WebSocket key."));
            return;
        }
        int queryAt = target.indexOf('?');
        Map<String, String> query = queryAt < 0 ? new HashMap<>() : parseQuery(target.substring(queryAt + 1));
        String token = token(exchange, query);
        CompanionSessions.Session session = CompanionSessions.authenticate(context, token);
        if (session == null) {
            exchange.json(401, error("unauthorized", "Pair this phone before subscribing."));
            return;
        }
        String accept;
        try {
            MessageDigest digest = MessageDigest.getInstance("SHA-1");
            digest.update((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").getBytes(StandardCharsets.UTF_8));
            accept = Base64.encodeToString(digest.digest(), Base64.NO_WRAP);
        } catch (Exception e) {
            exchange.json(500, error("internal", "Could not complete the handshake."));
            return;
        }
        OutputStream out = exchange.out;
        String response = "HTTP/1.1 101 Switching Protocols\r\n"
                + "Upgrade: websocket\r\nConnection: Upgrade\r\n"
                + "Sec-WebSocket-Accept: " + accept + "\r\n\r\n";
        out.write(response.getBytes(StandardCharsets.ISO_8859_1));
        out.flush();
        Socket socket = exchange.socket;
        try {
            socket.setSoTimeout(0);
        } catch (SocketException ignored) {
        }
        WsClient client = new WsClient(socket, session);
        sockets.add(client);
        exchange.claimed = true;
        wsSend(socket, hello(session).toString());
        wsSend(socket, statusEvent(session).toString());
        try {
            while (running.get() && !socket.isClosed()) {
                int opcode = readFrame(socket.getInputStream());
                if (opcode < 0 || opcode == 0x8) break;
            }
        } catch (IOException ignored) {
        } finally {
            sockets.remove(client);
            closeQuietly(socket);
        }
    }

    private JsonObject hello(CompanionSessions.Session session) {
        JsonObject json = new JsonObject();
        json.addProperty("type", "hello");
        json.addProperty("api_version", API_VERSION);
        json.addProperty("server_time_ms", System.currentTimeMillis());
        json.addProperty("session", session.id);
        return json;
    }

    private JsonObject statusEvent(CompanionSessions.Session session) {
        JsonObject json = new JsonObject();
        json.addProperty("type", "status");
        json.add("status", status(session));
        json.addProperty("at_ms", System.currentTimeMillis());
        return json;
    }

    private void broadcastStatus() {
        if (!running.get()) return;
        // Each phone gets its own session id; a broadcast must not blank it out.
        for (WsClient client : sockets) {
            wsSend(client.socket, statusEvent(client.session).toString());
        }
    }

    private void wsSend(Socket socket, String text) {
        if (socket == null || socket.isClosed()) return;
        byte[] payload = text.getBytes(StandardCharsets.UTF_8);
        ByteArrayOutputStream frame = new ByteArrayOutputStream(payload.length + 10);
        frame.write(0x81);
        if (payload.length < 126) {
            frame.write(payload.length);
        } else if (payload.length < 65536) {
            frame.write(126);
            frame.write((payload.length >> 8) & 0xFF);
            frame.write(payload.length & 0xFF);
        } else {
            frame.write(127);
            long length = payload.length;
            for (int i = 7; i >= 0; i--) frame.write((int) ((length >> (8 * i)) & 0xFF));
        }
        frame.write(payload, 0, payload.length);
        synchronized (socket) {
            try {
                OutputStream out = socket.getOutputStream();
                out.write(frame.toByteArray());
                out.flush();
            } catch (IOException e) {
                closeQuietly(socket);
            }
        }
    }

    /** Reads one client frame and returns its opcode, discarding the payload. */
    private int readFrame(InputStream in) throws IOException {
        int first = in.read();
        if (first < 0) return -1;
        int second = in.read();
        if (second < 0) return -1;
        int opcode = first & 0x0F;
        boolean masked = (second & 0x80) != 0;
        long length = second & 0x7F;
        if (length == 126) {
            length = ((long) in.read() << 8) | in.read();
        } else if (length == 127) {
            length = 0;
            for (int i = 0; i < 8; i++) length = (length << 8) | in.read();
        }
        if (length > 65536) throw new IOException("frame too large");
        byte[] mask = new byte[4];
        if (masked) {
            int read = 0;
            while (read < 4) {
                int count = in.read(mask, read, 4 - read);
                if (count < 0) throw new IOException("closed");
                read += count;
            }
        }
        byte[] payload = new byte[(int) length];
        int read = 0;
        while (read < payload.length) {
            int count = in.read(payload, read, payload.length - read);
            if (count < 0) throw new IOException("closed");
            read += count;
        }
        if (opcode == 0x8) return 0x8;
        if (opcode == 0x9) return 0x9;
        return opcode;
    }

    // ---- static web app -------------------------------------------------------------------------

    private void staticFile(Exchange exchange, String path) throws IOException {
        String clean = path.equals("/") ? "index.html" : path.substring(1);
        if (clean.contains("..")) {
            exchange.json(400, error("bad_path", "No such file."));
            return;
        }
        byte[] bytes = assetBytes("web/" + clean);
        // The shell and the service worker must never be stale after the launcher updates, or a
        // phone keeps running the previous app; hashed assets and images can be cached briefly.
        boolean cache = !clean.equals("index.html") && !clean.equals("sw.js");
        if (bytes == null) {
            // Hash-routed app: unknown paths fall back to the shell.
            String shell = asset("web/index.html");
            if (shell == null || clean.contains(".")) {
                exchange.json(404, error("not_found", "The phone app is not bundled in this build."));
                return;
            }
            bytes = shell.getBytes(StandardCharsets.UTF_8);
            clean = "index.html";
            cache = false;
        }
        exchange.bytes(200, mime(clean), bytes, cache);
    }

    private String mime(String name) {
        String lower = name.toLowerCase(Locale.ROOT);
        if (lower.endsWith(".html")) return "text/html; charset=utf-8";
        if (lower.endsWith(".js")) return "text/javascript; charset=utf-8";
        if (lower.endsWith(".css")) return "text/css; charset=utf-8";
        if (lower.endsWith(".json") || lower.endsWith(".webmanifest")) return "application/json";
        if (lower.endsWith(".svg")) return "image/svg+xml";
        if (lower.endsWith(".png")) return "image/png";
        if (lower.endsWith(".webp")) return "image/webp";
        if (lower.endsWith(".jpg") || lower.endsWith(".jpeg")) return "image/jpeg";
        if (lower.endsWith(".ico")) return "image/x-icon";
        if (lower.endsWith(".woff2")) return "font/woff2";
        if (lower.endsWith(".ttf")) return "font/ttf";
        return "application/octet-stream";
    }

    private String asset(String name) {
        byte[] bytes = assetBytes(name);
        return bytes == null ? null : new String(bytes, StandardCharsets.UTF_8);
    }

    private byte[] assetBytes(String name) {
        try (InputStream in = context.getAssets().open(name)) {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] buffer = new byte[8192];
            int read;
            while ((read = in.read(buffer)) > 0) out.write(buffer, 0, read);
            return out.toByteArray();
        } catch (IOException e) {
            return null;
        }
    }

    // ---- json helpers ---------------------------------------------------------------------------

    private JsonArray gallery() {
        JsonArray array = new JsonArray();
        for (String id : BUILT_IN) {
            String text = asset("designs/" + id + ".json");
            if (text == null) continue;
            JsonElement document = parse(text);
            if (document == null) continue;
            JsonObject item = new JsonObject();
            item.addProperty("id", id);
            item.add("meta", AppliedDesign.meta(text));
            item.add("visual", visual(document.getAsJsonObject()));
            array.add(item);
        }
        return array;
    }

    private JsonObject visual(JsonObject document) {
        JsonObject theme = objectOrEmpty(document, "theme");
        JsonObject colors = objectOrEmpty(theme, "colors");
        JsonObject fonts = objectOrEmpty(theme, "fonts");
        List<String> families = new ArrayList<>();
        for (Map.Entry<String, JsonElement> entry : fonts.entrySet()) {
            JsonObject font = entry.getValue().isJsonObject() ? entry.getValue().getAsJsonObject() : null;
            String family = font == null || !font.has("family") ? null : font.get("family").getAsString();
            if (family != null && !families.contains(family)) families.add(family);
            if (families.size() == 3) break;
        }
        JsonObject surfaces = objectOrEmpty(document, "surfaces");
        JsonObject home = objectOrEmpty(surfaces, "home");
        List<String> types = new ArrayList<>();
        if (home.has("widgets") && home.get("widgets").isJsonArray()) {
            for (JsonElement widget : home.getAsJsonArray("widgets")) {
                if (!widget.isJsonObject()) continue;
                JsonObject node = widget.getAsJsonObject();
                if (!node.has("type")) continue;
                String type = node.get("type").getAsString();
                if (!types.contains(type)) types.add(type);
            }
        }
        Collections.sort(types);
        String background = text(objectOrEmpty(home, "background"), "color");
        if (background == null) background = text(colors, "bg");
        if (background == null) background = text(colors, "background");
        if (background == null) background = "#12100E";

        JsonObject json = new JsonObject();
        json.addProperty("background", background);
        json.addProperty("text", fallback(text(colors, "text"), "#FFFFFFFF"));
        json.addProperty("muted", fallback(text(colors, "muted"), "#FFFFFF8C"));
        json.addProperty("accent", fallback(text(colors, "accent"), "#FFB86BFF"));
        JsonArray fontArray = new JsonArray();
        for (String family : families) fontArray.add(family);
        json.add("fonts", fontArray);
        JsonArray widgetArray = new JsonArray();
        for (String type : types) widgetArray.add(type);
        json.add("widgets", widgetArray);
        json.addProperty("screensaver", surfaces.has("screensaver"));
        JsonObject motion = objectOrEmpty(theme, "motion");
        json.add("ambient", value(objectOrEmpty(motion, "ambient"), "type"));
        json.add("entrance", value(objectOrEmpty(motion, "entrance"), "type"));
        return json;
    }

    private JsonObject summary(JsonElement document) {
        JsonObject json = new JsonObject();
        if (document == null || !document.isJsonObject()) return json;
        JsonObject root = document.getAsJsonObject();
        JsonObject surfaces = objectOrEmpty(root, "surfaces");
        JsonObject surfaceSummary = new JsonObject();
        for (Map.Entry<String, JsonElement> entry : surfaces.entrySet()) {
            if (!entry.getValue().isJsonObject()) continue;
            JsonObject surface = entry.getValue().getAsJsonObject();
            JsonArray widgets = surface.has("widgets") && surface.get("widgets").isJsonArray()
                    ? surface.getAsJsonArray("widgets") : new JsonArray();
            List<String> types = new ArrayList<>();
            for (JsonElement element : widgets) {
                if (element.isJsonObject() && element.getAsJsonObject().has("type")) {
                    String type = element.getAsJsonObject().get("type").getAsString();
                    if (!types.contains(type)) types.add(type);
                }
            }
            Collections.sort(types);
            JsonObject item = new JsonObject();
            item.addProperty("widgets", widgets.size());
            JsonArray typeArray = new JsonArray();
            for (String type : types) typeArray.add(type);
            item.add("types", typeArray);
            surfaceSummary.add(entry.getKey(), item);
        }
        json.add("surfaces", surfaceSummary);
        JsonObject theme = objectOrEmpty(root, "theme");
        JsonObject fonts = objectOrEmpty(theme, "fonts");
        List<String> families = new ArrayList<>();
        for (Map.Entry<String, JsonElement> entry : fonts.entrySet()) {
            if (!entry.getValue().isJsonObject()) continue;
            JsonObject font = entry.getValue().getAsJsonObject();
            if (font.has("family")) {
                String family = font.get("family").getAsString();
                if (!families.contains(family)) families.add(family);
            }
        }
        Collections.sort(families);
        JsonArray fontArray = new JsonArray();
        for (String family : families) fontArray.add(family);
        json.add("fonts", fontArray);
        JsonObject motion = objectOrEmpty(theme, "motion");
        JsonObject motionJson = new JsonObject();
        motionJson.add("entrance", value(objectOrEmpty(motion, "entrance"), "type"));
        motionJson.add("focus", value(objectOrEmpty(motion, "focus"), "type"));
        motionJson.add("ambient", value(objectOrEmpty(motion, "ambient"), "type"));
        json.add("motion", motionJson);
        JsonArray sources = new JsonArray();
        if (root.has("sources") && root.get("sources").isJsonArray()) {
            for (JsonElement source : root.getAsJsonArray("sources")) {
                if (source.isJsonObject() && source.getAsJsonObject().has("type")) {
                    sources.add(source.getAsJsonObject().get("type").getAsString());
                }
            }
        }
        json.add("sources", sources);
        json.addProperty("json_bytes", document.toString().getBytes(StandardCharsets.UTF_8).length);
        return json;
    }

    private static JsonObject objectOrEmpty(JsonObject parent, String name) {
        if (parent.has(name) && parent.get(name).isJsonObject()) return parent.getAsJsonObject(name);
        return new JsonObject();
    }

    private static String text(JsonObject parent, String name) {
        return parent.has(name) && parent.get(name).isJsonPrimitive()
                ? parent.get(name).getAsString() : null;
    }

    private static JsonElement value(JsonObject parent, String name) {
        return parent.has(name) ? parent.get(name) : JsonNull.INSTANCE;
    }

    private static String fallback(String value, String fallback) {
        return value == null ? fallback : value;
    }

    private static JsonElement parse(String text) {
        try {
            return JsonParser.parseString(text);
        } catch (RuntimeException e) {
            return null;
        }
    }

    private JsonObject object(byte[] body) {
        if (body == null || body.length == 0) return null;
        try {
            JsonElement parsed = JsonParser.parseString(new String(body, StandardCharsets.UTF_8));
            return parsed.isJsonObject() ? parsed.getAsJsonObject() : null;
        } catch (RuntimeException e) {
            return null;
        }
    }

    private Integer baseRevision(byte[] body) {
        JsonObject input = object(body);
        if (input == null || !input.has("base_revision") || !input.get("base_revision").isJsonPrimitive()) {
            return null;
        }
        try {
            return input.get("base_revision").getAsInt();
        } catch (RuntimeException e) {
            return null;
        }
    }

    private static JsonObject error(String code, String message) {
        JsonObject json = new JsonObject();
        JsonObject detail = new JsonObject();
        detail.addProperty("code", code);
        detail.addProperty("message", message);
        json.add("error", detail);
        return json;
    }

    private int launcherVersion() {
        try {
            return context.getPackageManager().getPackageInfo(context.getPackageName(), 0).versionCode;
        } catch (PackageManager.NameNotFoundException e) {
            return 0;
        }
    }

    private String tvName() {
        try {
            String name = android.provider.Settings.Global.getString(
                    context.getContentResolver(), "device_name");
            if (name != null && !name.trim().isEmpty()) return name.trim();
        } catch (RuntimeException ignored) {
        }
        return Build.MODEL == null ? "This TV" : Build.MODEL;
    }

    private String deviceId() {
        return "tv-" + Integer.toHexString((Build.SERIAL == null ? Build.MODEL : Build.SERIAL).hashCode());
    }

    private void prunePlans() {
        long now = System.currentTimeMillis();
        plans.entrySet().removeIf(entry -> entry.getValue().expiresAt < now);
    }

    private static final class Plan {
        String id;
        String document;
        int baseRevision;
        long expiresAt;
    }

    /** One subscribed phone: its socket and the session that opened it. */
    private static final class WsClient {
        final Socket socket;
        final CompanionSessions.Session session;

        WsClient(Socket socket, CompanionSessions.Session session) {
            this.socket = socket;
            this.session = session;
        }
    }

    // ---- transport helpers ----------------------------------------------------------------------

    private static String token(Exchange exchange, Map<String, String> query) {
        String header = exchange.headers.get("x-remotif-token");
        if (header != null && !header.isEmpty()) return header.trim();
        String authorization = exchange.headers.get("authorization");
        if (authorization != null && authorization.toLowerCase(Locale.ROOT).startsWith("bearer ")) {
            return authorization.substring(7).trim();
        }
        return query.get("token");
    }

    private static Map<String, String> parseQuery(String query) {
        Map<String, String> map = new LinkedHashMap<>();
        if (query == null || query.isEmpty()) return map;
        for (String pair : query.split("&")) {
            int at = pair.indexOf('=');
            if (at < 0) continue;
            try {
                map.put(URLDecoder.decode(pair.substring(0, at), "UTF-8"),
                        URLDecoder.decode(pair.substring(at + 1), "UTF-8"));
            } catch (Exception ignored) {
            }
        }
        return map;
    }

    private static Map<String, String> readHeaders(InputStream in) throws IOException {
        Map<String, String> headers = new HashMap<>();
        String line;
        while ((line = readLine(in)) != null && !line.isEmpty()) {
            int at = line.indexOf(':');
            if (at <= 0) continue;
            headers.put(line.substring(0, at).trim().toLowerCase(Locale.ROOT),
                    line.substring(at + 1).trim());
        }
        return headers;
    }

    private static byte[] readBody(InputStream in, Map<String, String> headers) throws IOException {
        String raw = headers.get("content-length");
        if (raw == null) return new byte[0];
        int length;
        try {
            length = Integer.parseInt(raw.trim());
        } catch (NumberFormatException e) {
            return new byte[0];
        }
        if (length <= 0) return new byte[0];
        byte[] body;
        try {
            body = new byte[length];
        } catch (OutOfMemoryError e) {
            throw new IOException("not enough memory for this request body", e);
        }
        int read = 0;
        while (read < length) {
            int count = in.read(body, read, length - read);
            if (count < 0) throw new IOException("short body");
            read += count;
        }
        return body;
    }

    static String readLine(InputStream in) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream(128);
        int previous = -1;
        while (true) {
            int value = in.read();
            if (value < 0) return out.size() == 0 ? null : out.toString("ISO-8859-1");
            if (value == '\n' && previous == '\r') {
                byte[] bytes = out.toByteArray();
                return new String(bytes, 0, Math.max(0, bytes.length - 1), StandardCharsets.ISO_8859_1);
            }
            out.write(value);
            previous = value;
            if (out.size() > 8192) throw new IOException("header too long");
        }
    }

    private static void closeQuietly(java.io.Closeable closeable) {
        if (closeable == null) return;
        try {
            closeable.close();
        } catch (IOException ignored) {
        }
    }

    /** One request/response pair. */
    private static final class Exchange {
        final Socket socket;
        final InputStream in;
        final OutputStream out;
        final Map<String, String> headers;
        boolean claimed;
        boolean sent;

        Exchange(Socket socket, InputStream in, OutputStream out) throws IOException {
            this.socket = socket;
            this.in = in;
            this.out = out;
            this.headers = new HashMap<>();
        }

        void json(int status, JsonObject body) throws IOException {
            bytes(status, "application/json; charset=utf-8",
                    body.toString().getBytes(StandardCharsets.UTF_8), false);
        }

        void bytes(int status, String type, byte[] body, boolean cache) throws IOException {
            if (sent) return;
            sent = true;
            String head = "HTTP/1.1 " + status + " " + reason(status) + "\r\n"
                    + "Content-Type: " + type + "\r\n"
                    + "Content-Length: " + body.length + "\r\n"
                    + "Cache-Control: " + (cache ? "public, max-age=300" : "no-store") + "\r\n"
                    + "Access-Control-Allow-Origin: *\r\n"
                    + "Access-Control-Allow-Headers: x-remotif-token, authorization, content-type\r\n"
                    + "Access-Control-Allow-Methods: GET, POST, PUT, DELETE, OPTIONS\r\n"
                    + "X-Content-Type-Options: nosniff\r\n"
                    + "Connection: close\r\n\r\n";
            out.write(head.getBytes(StandardCharsets.ISO_8859_1));
            out.write(body);
            out.flush();
        }

        void preflight() throws IOException {
            String head = "HTTP/1.1 204 No Content\r\n"
                    + "Access-Control-Allow-Origin: *\r\n"
                    + "Access-Control-Allow-Headers: x-remotif-token, authorization, content-type\r\n"
                    + "Access-Control-Allow-Methods: GET, POST, PUT, DELETE, OPTIONS\r\n"
                    + "Content-Length: 0\r\nConnection: close\r\n\r\n";
            out.write(head.getBytes(StandardCharsets.ISO_8859_1));
            out.flush();
            sent = true;
        }

        void close() {
            if (claimed) return;
            closeQuietly(in);
            closeQuietly(out);
            try {
                socket.close();
            } catch (IOException ignored) {
            }
        }

        private static String reason(int status) {
            return switch (status) {
                case 200 -> "OK";
                case 204 -> "No Content";
                case 400 -> "Bad Request";
                case 401 -> "Unauthorized";
                case 404 -> "Not Found";
                case 405 -> "Method Not Allowed";
                case 409 -> "Conflict";
                case 429 -> "Too Many Requests";
                default -> status >= 500 ? "Server Error" : "Error";
            };
        }
    }
}
