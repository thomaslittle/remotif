package com.gathin.tvhome.design;

import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.graphics.drawable.Drawable;
import android.provider.Settings;
import android.widget.Toast;

import com.gathin.tvhome.AppColors;
import com.gathin.tvhome.R;
import com.gathin.tvhome.core.home.HomeLayout;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/**
 * Launchable TV apps for dock and applist widgets: the same leanback-launcher entries and hidden
 * list as the native Home, read once per render. Each call hands out fresh drawables so two
 * widgets showing one app never fight over a drawable's bounds.
 */
final class DesignApps {
    /** The app last opened from a design, for the {@code ON SCREEN} status of row tiles. */
    private static volatile String lastLaunched;

    private final Context context;
    private List<Entry> entries;

    static String lastLaunched() {
        return lastLaunched;
    }

    private static final class Entry {
        final String pkg;
        final String label;
        final ComponentName component;
        final Drawable icon;
        final Drawable banner;
        final int color;

        Entry(String pkg, String label, ComponentName component, Drawable icon, Drawable banner, int color) {
            this.pkg = pkg;
            this.label = label;
            this.component = component;
            this.icon = icon;
            this.banner = banner;
            this.color = color;
        }

        DesignContext.App app() {
            return new DesignContext.App(pkg, label, copy(icon), copy(banner), color);
        }
    }

    DesignApps(Context context) {
        this.context = context;
    }

    /** Forget the cached list so the next read sees installs and removals. */
    void invalidate() {
        entries = null;
    }

    List<DesignContext.App> all() {
        List<DesignContext.App> out = new ArrayList<>();
        for (Entry e : entries()) out.add(e.app());
        return out;
    }

    /** Explicit packages in order, or this TV's dock (live Home setting, then config.xml). */
    List<DesignContext.App> dock(List<String> packages) {
        List<String> wanted = packages;
        if (wanted == null || wanted.isEmpty()) {
            HomeLayout layout = HomeLayout.decode(
                    Settings.Global.getString(context.getContentResolver(), HomeLayout.SETTING));
            wanted = layout != null && layout.dock != null && !layout.dock.isEmpty() ? layout.dock
                    : Arrays.asList(context.getResources().getStringArray(R.array.dock_apps));
        }
        Map<String, Entry> byPackage = new HashMap<>();
        for (Entry e : entries()) byPackage.put(e.pkg, e);
        List<DesignContext.App> out = new ArrayList<>();
        Set<String> seen = new HashSet<>();
        for (String pkg : wanted) {
            Entry e = byPackage.get(pkg);
            if (e != null && seen.add(pkg)) out.add(e.app());
        }
        return out;
    }

    void launch(DesignContext.App app) {
        Entry match = null;
        for (Entry e : entries()) if (e.pkg.equals(app.packageName)) match = e;
        Intent intent;
        if (match != null) {
            intent = new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LEANBACK_LAUNCHER)
                    .setComponent(match.component);
        } else {
            PackageManager pm = context.getPackageManager();
            intent = pm.getLeanbackLaunchIntentForPackage(app.packageName);
            if (intent == null) intent = pm.getLaunchIntentForPackage(app.packageName);
        }
        if (intent == null) return;
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_RESET_TASK_IF_NEEDED);
        try {
            context.startActivity(intent);
            lastLaunched = app.packageName;
        } catch (Exception e) {
            Toast.makeText(context, "Can't open " + app.label, Toast.LENGTH_SHORT).show();
        }
    }

    private List<Entry> entries() {
        if (entries != null) return entries;
        PackageManager pm = context.getPackageManager();
        Set<String> hidden = new HashSet<>(Arrays.asList(context.getResources().getStringArray(R.array.hidden_apps)));
        Intent probe = new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LEANBACK_LAUNCHER);
        List<Entry> fresh = new ArrayList<>();
        Set<String> seen = new HashSet<>();
        try {
            for (ResolveInfo ri : pm.queryIntentActivities(probe, 0)) {
                if (ri.activityInfo == null) continue;
                String pkg = ri.activityInfo.packageName;
                if (pkg.equals(context.getPackageName()) || hidden.contains(pkg) || !seen.add(pkg)) continue;
                Drawable banner = ri.activityInfo.loadBanner(pm);
                if (banner == null) banner = ri.activityInfo.applicationInfo.loadBanner(pm);
                Drawable icon = ri.loadIcon(pm);
                String label = String.valueOf(ri.loadLabel(pm));
                int color = AppColors.vivid(banner != null ? banner : icon) | 0xFF000000;
                fresh.add(new Entry(pkg, label, new ComponentName(pkg, ri.activityInfo.name), icon, banner, color));
            }
        } catch (RuntimeException ignored) {
            // Package manager died mid-query; show what we have.
        }
        Collections.sort(fresh, (a, b) -> a.label.compareToIgnoreCase(b.label));
        entries = fresh;
        return entries;
    }

    private static Drawable copy(Drawable d) {
        if (d == null) return null;
        Drawable.ConstantState state = d.getConstantState();
        return state == null ? d : state.newDrawable().mutate();
    }
}
