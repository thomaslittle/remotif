package com.gathin.tvhome.design.widgets;

import android.view.View;
import android.widget.PopupMenu;
import android.widget.Toast;

import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.DesignWidget;
import com.gathin.tvhome.design.Style;
import com.gathin.tvhome.design.DesignStore;
import com.gathin.tvhome.design.apps.DesignAppEdit;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

/** {@code dock} and {@code applist}: focusable app tiles in any {@code tileStyle}. */
final class AppWidgets implements DesignWidget, AppTileView.MenuHost {
    private static final Set<String> STYLES = Collections.unmodifiableSet(new HashSet<>(Arrays.asList(
            "banner", "icon", "circle", "text", "index", "row", "swatch", "poster", "shard")));

    static DesignWidget dock(WidgetNode node, Style style, DesignContext ctx) {
        return new AppWidgets(node, style, ctx, false);
    }

    static DesignWidget applist(WidgetNode node, Style style, DesignContext ctx) {
        return new AppWidgets(node, style, ctx, true);
    }

    private final DesignContext ctx;
    private final Style style;
    private final boolean list;
    private final AppTileView.Look look;
    private final TileGrid grid;
    private final String widgetId;
    private List<String> shownPackages = new ArrayList<>();
    private List<String> editOrder;
    private String movePackage;

    private AppWidgets(WidgetNode node, Style style, DesignContext ctx, boolean list) {
        this.ctx = ctx;
        this.style = style;
        this.list = list;
        this.widgetId = node.id();
        String kind = style.prop("tileStyle", "banner");
        if (!STYLES.contains(kind)) kind = "banner";
        float iconSize = ctx.px(style.prop("iconSize", list ? 72.0 : 64.0));
        look = new AppTileView.Look(kind, style, ctx, iconSize,
                style.propColors("palette"), node.style().containsKey("color"),
                node.style().containsKey("radius"), node.props());
        int columns = style.prop("columns", list ? 5 : 0);
        int rows = list ? style.prop("rows", 0) : 0;
        float spacing = ctx.px(style.prop("spacing", list ? 24.0 : 28.0));
        boolean horizontal = list && "horizontal".equals(style.prop("orientation", "vertical"));
        grid = new TileGrid(ctx.android(), look, columns, rows, spacing, list, horizontal);
        grid.setEndPadding(ctx.px(style.prop("endPadding", 0.0)));
        reload();
    }

    /**
     * The dock uses an explicit package list, this TV's own dock when that list is empty, or every
     * launchable app with {@code showAll}. The applist starts from every launchable app, puts
     * {@code pinned} packages first in their listed order and skips {@code exclude} (with {@code hidden} kept as an older alias). {@code limit: 0} means no cap.
     */
    private List<DesignContext.App> apps() {
        List<DesignContext.App> out = new ArrayList<>();
        if (list) {
            Set<String> skip = new HashSet<>(style.props("exclude"));
            skip.addAll(style.props("hidden"));
            List<DesignContext.App> all = ctx.allApps();
            // pinned packages lead in the listed order; the rest keep the alphabetical order.
            for (String pkg : style.props("pinned")) {
                for (DesignContext.App app : all) {
                    if (app.packageName.equals(pkg) && !skip.contains(pkg)) { out.add(app); skip.add(pkg); break; }
                }
            }
            for (DesignContext.App app : all) if (!skip.contains(app.packageName)) out.add(app);
        } else {
            List<DesignContext.App> base = style.prop("showAll", false)
                    ? ctx.allApps() : ctx.dockApps(style.props("apps"));
            if (base != null) out.addAll(base);
        }
        int limit = Math.max(0, style.prop("limit", 0));
        if (limit > 0 && out.size() > limit) out = new ArrayList<>(out.subList(0, limit));
        if (editOrder != null) {
            List<DesignContext.App> ordered = new ArrayList<>();
            for (String pkg : editOrder) {
                for (DesignContext.App app : out) {
                    if (app.packageName.equals(pkg)) { ordered.add(app); break; }
                }
            }
            for (DesignContext.App app : out) {
                boolean seen = false;
                for (DesignContext.App item : ordered) if (item.packageName.equals(app.packageName)) seen = true;
                if (!seen) ordered.add(app);
            }
            out = ordered;
        }
        return out;
    }

    /** Rebuilds the tiles when the set of apps changed (installs, a new dock). */
    private void reload() {
        List<DesignContext.App> apps = apps();
        if (apps == null) apps = new ArrayList<>();
        List<String> packages = new ArrayList<>();
        for (DesignContext.App app : apps) packages.add(app.packageName);
        if (packages.equals(shownPackages) && grid.getChildCount() == apps.size() && !packages.isEmpty()) return;
        shownPackages = packages;
        List<AppTileView> tiles = new ArrayList<>();
        for (int i = 0; i < apps.size(); i++) {
            AppTileView tile = new AppTileView(ctx.android(), look, apps.get(i), i);
            tile.setMenuHost(this);
            if (movePackage != null && movePackage.equals(apps.get(i).packageName)) tile.setMoving(true);
            tiles.add(tile);
        }
        View focused = grid.getFocusedChild();
        grid.setTiles(tiles);
        if (!ctx.screensaver()) for (AppTileView tile : tiles) ctx.attachFocus(tile, tile.ink(), tile.tileFill());
        if (movePackage != null) {
            for (AppTileView tile : tiles) {
                if (movePackage.equals(tile.packageName())) { tile.requestFocus(); break; }
            }
        } else if (focused != null && !tiles.isEmpty()) tiles.get(0).requestFocus();
    }

    @Override
    public View view() {
        return grid;
    }

    @Override
    public void start() {
        reload();
    }

    @Override
    public void openMenu(AppTileView tile, int index) {
        PopupMenu menu = new PopupMenu(ctx.android(), tile);
        menu.getMenu().add("Move");
        menu.getMenu().add("Remove from Home");
        menu.setOnMenuItemClickListener(item -> {
            if ("Move".equals(item.getTitle().toString())) {
                beginMove(index);
            } else {
                removeApp(shownPackages.get(Math.max(0, Math.min(shownPackages.size() - 1, index))));
            }
            return true;
        });
        menu.show();
    }

    private void beginMove(int index) {
        if (shownPackages.isEmpty()) return;
        editOrder = new ArrayList<>(shownPackages);
        movePackage = editOrder.get(Math.max(0, Math.min(editOrder.size() - 1, index)));
        reload();
        Toast.makeText(ctx.android(), "Move with arrows · OK to place · Back to cancel",
                Toast.LENGTH_LONG).show();
    }

    @Override
    public void move(int direction) {
        if (editOrder == null || movePackage == null || editOrder.size() < 2) return;
        int from = editOrder.indexOf(movePackage);
        if (from < 0) return;
        int to = Math.floorMod(from + direction, editOrder.size());
        editOrder.remove(from);
        editOrder.add(to, movePackage);
        reload();
        Toast.makeText(ctx.android(), "Position " + (to + 1) + " of " + editOrder.size(),
                Toast.LENGTH_SHORT).show();
    }

    @Override
    public void commitMove() {
        if (editOrder == null) return;
        List<String> order = new ArrayList<>(editOrder);
        String moved = movePackage;
        editOrder = null;
        movePackage = null;
        persist(order, null);
        reload();
        if (moved != null) Toast.makeText(ctx.android(), "App order saved", Toast.LENGTH_SHORT).show();
    }

    @Override
    public void cancelMove() {
        editOrder = null;
        movePackage = null;
        reload();
    }

    private void removeApp(String packageName) {
        List<String> order = new ArrayList<>(shownPackages);
        order.remove(packageName);
        persist(order, packageName);
        Toast.makeText(ctx.android(), "Removed from Home. Not uninstalled; restore in Designer › Apps.",
                Toast.LENGTH_LONG).show();
    }

    /** Re-read, reapply this field edit, and write only when the design revision is unchanged. */
    private void persist(List<String> order, String remove) {
        String before = DesignStore.readJson(ctx.android(), DesignStore.SETTING);
        if (before == null) return;
        for (int attempt = 0; attempt < 3; attempt++) {
            String next = DesignAppEdit.apply(before, widgetId, list, order, remove);
            if (next == null) return;
            String now = DesignStore.readJson(ctx.android(), DesignStore.SETTING);
            if (!java.util.Objects.equals(DesignStore.fingerprint(before), DesignStore.fingerprint(now))) {
                before = now;
                continue;
            }
            try {
                DesignStore.write(ctx.android(), next);
                return;
            } catch (RuntimeException error) {
                before = DesignStore.readJson(ctx.android(), DesignStore.SETTING);
                if (before == null) return;
            }
        }
        Toast.makeText(ctx.android(), "The design changed elsewhere. Reopen the menu and try again.",
                Toast.LENGTH_LONG).show();
    }

    @Override
    public List<View> focusables() {
        if (ctx.screensaver()) return java.util.Collections.emptyList();
        return grid.focusables();
    }

    @Override
    public boolean focusEntering(float screenX, float screenY) {
        return !ctx.screensaver() && grid.focusEntering(screenX, screenY);
    }
}
