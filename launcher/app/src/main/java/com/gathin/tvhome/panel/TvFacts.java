package com.gathin.tvhome.panel;

import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.app.role.RoleManager;
import android.os.Build;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.provider.Settings;

import java.io.File;

/**
 * What this TV is actually set to, read fresh each time (docs/omarchytv-implementation.md, P0
 * identity): the default Home, the screensaver, this package's version and build type, and whether
 * an older Remotif-era launcher package is still installed beside it. Every fact comes from
 * Android; none is inferred from what Remotif last wrote. Nothing here changes a setting.
 */
final class TvFacts {
    /** Older application ids from brand.json; they are separate apps, not this one. */
    private static final String[] LEGACY = {"com.gathin.tvhome", "dev.tvstudio.launcher"};

    final String defaultHome;
    final HomeStatus homeStatus;
    final String homeRoleStatus;
    final boolean remotifIsHome;
    /** True when Remotif's accessibility Home-button service is configured and enabled. */
    final boolean homeKeyService;
    final String screensaver;
    final boolean remotifIsScreensaver;
    final String version;
    final boolean debuggable;
    final String legacy;
    /** Package id of the older launcher, for Android's own uninstall confirmation. */
    final String legacyPackage;
    /** True when this TV resolves the system Home-app chooser (the Home role screen). */
    final boolean canChooseHome;

    private TvFacts(String defaultHome, boolean remotifIsHome, String screensaver,
                    boolean remotifIsScreensaver, String version, boolean debuggable, String legacy,
                    boolean canChooseHome, boolean homeKeyService, String legacyPackage, HomeStatus homeStatus, String homeRoleStatus) {
        this.homeStatus = homeStatus;
        this.homeRoleStatus = homeRoleStatus;
        this.homeKeyService = homeKeyService;
        this.legacyPackage = legacyPackage;
        this.defaultHome = defaultHome;
        this.remotifIsHome = remotifIsHome;
        this.screensaver = screensaver;
        this.remotifIsScreensaver = remotifIsScreensaver;
        this.version = version;
        this.debuggable = debuggable;
        this.legacy = legacy;
        this.canChooseHome = canChooseHome;
    }

    static Intent chooseHomeIntent() {
        return new Intent(Settings.ACTION_HOME_SETTINGS);
    }

    static TvFacts read(Context context) {
        PackageManager pm = context.getPackageManager();
        String self = context.getPackageName();

        String home = "Unknown";
        boolean remotifHome = false;
        try {
            ResolveInfo ri = pm.resolveActivity(new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_HOME),
                    PackageManager.MATCH_DEFAULT_ONLY);
            if (ri != null && ri.activityInfo != null) {
                String pkg = ri.activityInfo.packageName;
                if ("android".equals(pkg)) {
                    home = "None set (Android asks)";
                } else {
                    remotifHome = self.equals(pkg);
                    home = label(pm, pkg);
                }
            }
        } catch (RuntimeException ignored) {
        }

        String role = null, roleStatus = "Unavailable";
        if (Build.VERSION.SDK_INT >= 29) {
            try {
                RoleManager roles = context.getSystemService(RoleManager.class);
                if (roles != null && roles.isRoleAvailable(RoleManager.ROLE_HOME)) {
                    boolean held = roles.isRoleHeld(RoleManager.ROLE_HOME);
                    roleStatus = held ? "Remotif" : "Remotif not selected";
                    if (held) role = label(pm, self);
                }
            } catch (RuntimeException ignored) { /* report unknown, never use resolver as selection */ }
        }
        boolean service = com.gathin.tvhome.HomeButtonGuard.isOn(context);
        HomeStatus homeStatus = new HomeStatus(role, home, service,
                com.gathin.tvhome.HomeKeyService.available(), remotifHome);

        String saver = "Unknown";
        boolean remotifSaver = false;
        try {
            String raw = Settings.Secure.getString(context.getContentResolver(), "screensaver_components");
            ComponentName first = raw == null || raw.isEmpty() ? null
                    : ComponentName.unflattenFromString(raw.split(",")[0]);
            if (first == null) {
                saver = "None";
            } else {
                remotifSaver = self.equals(first.getPackageName());
                saver = label(pm, first.getPackageName());
            }
        } catch (RuntimeException ignored) {
        }

        String version = "?";
        boolean debug = false;
        try {
            PackageInfo info = pm.getPackageInfo(self, 0);
            version = info.versionName;
            debug = (info.applicationInfo.flags & ApplicationInfo.FLAG_DEBUGGABLE) != 0;
        } catch (PackageManager.NameNotFoundException ignored) {
        }

        String legacy = null, legacyPkg = null;
        for (String pkg : LEGACY) {
            try {
                PackageInfo info = pm.getPackageInfo(pkg, 0);
                legacyPkg = pkg;
                legacy = label(pm, pkg) + " " + info.versionName + "  (" + pkg + ")";
                break;
            } catch (PackageManager.NameNotFoundException ignored) {
            }
        }

        boolean chooser = pm.resolveActivity(chooseHomeIntent(), 0) != null;
        return new TvFacts(home, remotifHome, saver, remotifSaver, version, debug, legacy, chooser,
                service, legacyPkg, homeStatus, roleStatus);
    }

    private static String label(PackageManager pm, String pkg) {
        try {
            return pm.getApplicationLabel(pm.getApplicationInfo(pkg, 0)).toString();
        } catch (PackageManager.NameNotFoundException e) {
            return pkg;
        }
    }

    // ---- motif --------------------------------------------------------------------------------

    /** What Motif can honestly say from the TV alone; no network, provider or account is probed. */
    static final class Motif {
        boolean companionOn;
        int pairedPhones;
        /** When Remotif on a computer last sent a native scene review, or 0 for never. */
        long lastReviewMs;
        /** Reviews in the transport journal that are neither applied, cancelled nor refused. */
        int openReviews;
    }

    static Motif motif(Context context) {
        Motif m = new Motif();
        try {
            m.companionOn = com.gathin.tvhome.companion.CompanionRuntime.running();
            m.pairedPhones = com.gathin.tvhome.companion.CompanionSessions.list(context).size();
        } catch (RuntimeException ignored) {
        }
        File journal = new File(context.getFilesDir(), "local-transport-journal.json");
        if (journal.isFile()) {
            m.lastReviewMs = journal.lastModified();
            try {
                String text = new String(java.nio.file.Files.readAllBytes(journal.toPath()),
                        java.nio.charset.StandardCharsets.UTF_8);
                com.google.gson.JsonElement root = com.google.gson.JsonParser.parseString(text);
                if (root.isJsonObject()) {
                    for (java.util.Map.Entry<String, com.google.gson.JsonElement> e : root.getAsJsonObject().entrySet()) {
                        if (!e.getValue().isJsonObject()) continue;
                        com.google.gson.JsonElement state = e.getValue().getAsJsonObject().get("state");
                        String s = state == null || state.isJsonNull() ? "" : state.getAsString();
                        if (!s.equals("applied") && !s.equals("cancelled") && !s.equals("not_applied")) m.openReviews++;
                    }
                }
            } catch (Exception ignored) {
            }
        }
        return m;
    }

    // ---- storage ------------------------------------------------------------------------------

    /** Remotif's own footprint by category, in bytes (logical file sizes). */
    static final class Storage {
        long apk, downloads, previews, art, other;
        /** Old preview and experiment files from earlier Remotif versions. */
        long scene;
        int previewCount;

        long dataTotal() {
            return downloads + previews + art + other;
        }
    }

    /** Walks only Remotif's own private directories; reads sizes, never contents. */
    static Storage storage(Context context) {
        Storage s = new Storage();
        try {
            s.apk = new File(context.getApplicationInfo().sourceDir).length();
        } catch (RuntimeException ignored) {
        }
        File files = context.getFilesDir();
        File[] top = files.listFiles();
        if (top != null) {
            for (File f : top) {
                String name = f.getName();
                if (isSceneLeftover(name)) s.scene += size(f);
                if (name.equals("design-cache")) {
                    s.downloads += size(f);
                } else if (name.equals("scene-assets")) {
                    s.art += size(f);
                } else if (name.startsWith("native-preview-") || name.startsWith("last-native-preview.")) {
                    s.previews += f.length();
                    if (name.endsWith(".png")) s.previewCount++;
                } else {
                    s.other += size(f);
                }
            }
        }
        File root = files.getParentFile();
        if (root != null) {
            for (String dir : new String[]{"no_backup", "shared_prefs", "cache", "app_textures"}) {
                s.other += size(new File(root, dir));
            }
        }
        return s;
    }

    /** Files and folders earlier Remotif experiments wrote; current features do not read them. */
    static boolean isSceneLeftover(String name) {
        return name.startsWith("native-preview-") || name.startsWith("last-native-preview.")
                || name.startsWith("local-scene.") || name.startsWith("local-transport-")
                || name.startsWith("local-art-") || name.equals("local-ambient.mp4")
                || name.equals("scene-assets") || name.equals("renderbench");
    }

    /** The person's explicit "Free up space": old experiment leftovers (see {@link #isSceneLeftover}). */
    static void clearSceneLeftovers(Context context) {
        File[] top = context.getFilesDir().listFiles();
        if (top != null) for (File f : top) if (isSceneLeftover(f.getName())) delete(f, true);
    }

    /** The person's explicit "Free up space": downloaded design images and text, all re-fetchable. */
    static void clearDownloads(Context context) {
        delete(new File(context.getFilesDir(), "design-cache"), false);
    }

    private static void delete(File f, boolean self) {
        File[] children = f.listFiles();
        if (children != null) for (File c : children) delete(c, true);
        if (self) f.delete();
    }

    private static long size(File f) {
        if (f.isFile()) return f.length();
        long total = 0;
        File[] children = f.listFiles();
        if (children != null) for (File c : children) total += size(c);
        return total;
    }
}
