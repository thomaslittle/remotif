package com.gathin.tvhome;

import android.app.Activity;
import android.app.AlertDialog;
import android.graphics.Color;
import android.graphics.Typeface;
import android.widget.ImageView;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.StateListDrawable;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import com.gathin.tvhome.design.AppliedDesign;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;

/**
 * On-TV template picker. Lists designs saved through Remotif first, then the designs bundled in
 * this launcher, marks the one showing,
 * and applies another through the existing {@link AppliedDesign} path (exact previous design
 * kept for Undo). D-pad first, Back returns.
 */
public class TemplatePickerActivity extends Activity {
    private final Handler main = new Handler(Looper.getMainLooper());
    private LinearLayout list;
    private TextView status;
    private String currentName = "";
    private Typeface outfit;
    private Typeface outfitBold;
    private final List<Template> templates = new ArrayList<>();

    private static final class Template {
        final String id;
        final String name;
        final String json;
        /** A custom design saved through Remotif (MCP save_design), not bundled. */
        final boolean saved;

        Template(String id, String name, String json, boolean saved) {
            this.id = id;
            this.name = name;
            this.json = json;
            this.saved = saved;
        }
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        outfit = TvType.regular(this);
        outfitBold = TvType.bold(this);
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setPadding(dp(60), dp(36), dp(60), dp(24));
        root.setBackgroundColor(Color.rgb(20, 17, 13));

        LinearLayout brand = new LinearLayout(this);
        brand.setGravity(Gravity.CENTER_VERTICAL);
        ImageView mark = new ImageView(this);
        mark.setImageResource(R.drawable.brand_mark);
        brand.addView(mark, new LinearLayout.LayoutParams(dp(26), dp(26)));
        TextView word = text("Remotif", 22, 0xFFF4ECDF, Typeface.BOLD);
        word.setPadding(dp(10), 0, 0, 0);
        brand.addView(word);
        root.addView(brand);

        TextView eyebrow = text("TEMPLATES", 15, 0xFFE8A31A, Typeface.BOLD);
        eyebrow.setPadding(0, dp(22), 0, 0);
        root.addView(eyebrow);
        root.addView(text("Choose a Home", 38, 0xFFF4ECDF, Typeface.BOLD));
        status = text("", 17, 0xFFC8BBA8, Typeface.NORMAL);
        status.setPadding(0, dp(6), 0, dp(16));
        root.addView(status);

        list = new LinearLayout(this);
        list.setOrientation(LinearLayout.VERTICAL);
        ScrollView scroll = new ScrollView(this);
        scroll.addView(list);
        root.addView(scroll, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));

        setContentView(root);
        load();
    }

    private void load() {
        status.setText("Reading the templates in this launcher…");
        new Thread(() -> {
            List<Template> found = new ArrayList<>();
            try {
                String catalog = read("designs/home-templates.txt");
                if (catalog == null) throw new IllegalStateException("Missing Home layouts");
                for (String id : catalog.trim().split("\n")) {
                    String file = id + ".json";
                    String json = read("designs/" + file);
                    if (json == null) continue;
                    JsonObject meta = JsonParser.parseString(json).getAsJsonObject()
                            .getAsJsonObject("meta");
                    String name = meta != null && meta.has("name")
                            ? meta.get("name").getAsString() : file.replace(".json", "");
                    found.add(new Template(file.replace(".json", ""), name, json, false));
                }
            } catch (Exception ignored) {
            }
            found.addAll(0, savedDesigns());
            AppliedDesign.State state = AppliedDesign.state(this);
            String applied = state.applied;
            String showing = "";
            if (applied != null) {
                try {
                    JsonObject meta = JsonParser.parseString(applied).getAsJsonObject()
                            .getAsJsonObject("meta");
                    if (meta != null && meta.has("name")) showing = meta.get("name").getAsString();
                } catch (RuntimeException ignored) {
                }
            }
            String finalShowing = showing;
            main.post(() -> {
                templates.clear();
                templates.addAll(found);
                currentName = finalShowing;
                render();
            });
        }, "template-catalog").start();
    }

    /**
     * Designs saved through Remotif's MCP (save_design): {@code Settings.Global
     * remotif_saved_designs} lists them, each stored as hex under {@code remotif_saved_design_<id>}
     * like remotif_design. Settings outlive launcher reinstalls and applying another template.
     */
    private List<Template> savedDesigns() {
        List<Template> out = new ArrayList<>();
        try {
            String index = android.provider.Settings.Global.getString(getContentResolver(), "remotif_saved_designs");
            if (index == null) return out;
            for (com.google.gson.JsonElement e : JsonParser.parseString(index).getAsJsonArray()) {
                JsonObject entry = e.getAsJsonObject();
                String id = entry.get("id").getAsString();
                String json = com.gathin.tvhome.design.DesignStore.readJson(
                        TemplatePickerActivity.this, "remotif_saved_design_" + id);
                if (json == null || com.gathin.tvhome.design.DesignStore.parse(json) == null) continue;
                out.add(new Template(id, entry.get("name").getAsString(), json, true));
            }
        } catch (RuntimeException ignored) {
            // An unreadable index lists no saved designs; the bundled templates still show.
        }
        return out;
    }

    private void render() {
        list.removeAllViews();
        status.setText(currentName.isEmpty()
                ? "No design is applied. Choose one below."
                : "Showing " + currentName + " · revision " + AppliedDesign.state(this).revision);
        boolean currentIsBuiltIn = false;
        for (Template template : templates) {
            boolean showing = template.name.equals(currentName);
            currentIsBuiltIn |= showing;
            list.addView(row(
                    template.name,
                    showing ? "Showing now" : template.saved ? "Saved design" : "Template",
                    showing,
                    () -> confirm(template)));
        }
        if (!currentIsBuiltIn && !currentName.isEmpty()) {
            TextView note = text("The design showing now, " + currentName + ", is not a bundled template or a saved design.",
                    15, 0xFFC8BBA8, Typeface.NORMAL);
            note.setPadding(dp(16), dp(6), 0, dp(10));
            list.addView(note);
        }
        list.addView(row("Restore the previous design", "Exact design and screensaver", false, () -> {
            RemotifDialog.show(this, "Restore the previous design?",
                    "The exact design and screensaver saved before the last apply come back.",
                    "Keep this design", "Restore", () -> runApply(null));
        }));
        if (list.getChildCount() > 0) list.getChildAt(0).requestFocus();
    }

    private void confirm(Template template) {
        RemotifDialog.show(this, "Apply " + template.name + "?",
                "The design showing now is kept for an exact Undo. Nothing else on the TV changes.",
                "Cancel", "Apply", () -> runApply(template));
    }

    private void runApply(Template template) {
        new Thread(() -> {
            try {
                if (template == null) {
                    AppliedDesign.undo(this, null);
                } else {
                    AppliedDesign.apply(this, template.json, null);
                }
                main.post(() -> {
                    Toast.makeText(this, template == null ? "Previous design restored."
                            : template.name + " applied.", Toast.LENGTH_SHORT).show();
                    load();
                });
            } catch (Exception failure) {
                main.post(() -> Toast.makeText(this, "That did not apply: " + failure.getMessage(),
                        Toast.LENGTH_LONG).show());
            }
        }, "template-apply").start();
    }

    private String read(String asset) {
        try (BufferedReader reader = new BufferedReader(
                new InputStreamReader(getAssets().open(asset), StandardCharsets.UTF_8))) {
            StringBuilder out = new StringBuilder();
            String line;
            while ((line = reader.readLine()) != null) out.append(line).append('\n');
            return out.toString();
        } catch (Exception missing) {
            return null;
        }
    }

    private TextView text(String value, int sizeSp, int color, int style) {
        TextView view = new TextView(this);
        view.setText(value);
        view.setTextSize(sizeSp);
        view.setTextColor(color);
        view.setTypeface(TvType.of(this, style));
        return view;
    }

    /** One panel-style row: icon, bold label, muted hint, amber focus outline. */
    private LinearLayout row(String label, String hint, boolean current, Runnable action) {
        LinearLayout row = new LinearLayout(this);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setFocusable(true);
        row.setPadding(dp(14), dp(6), dp(16), dp(6));
        row.setBackground(focusBackground());
        ImageView icon = new ImageView(this);
        icon.setImageResource(R.drawable.brand_mark);
        row.addView(icon, new LinearLayout.LayoutParams(dp(22), dp(22)));
        TextView title = text(label, 20, current ? 0xFFF0B45C : 0xFFF4ECDF, Typeface.BOLD);
        title.setPadding(dp(16), 0, dp(12), 0);
        title.setSingleLine(true);
        title.setEllipsize(android.text.TextUtils.TruncateAt.END);
        row.addView(title, new LinearLayout.LayoutParams(0, -2, 1f));
        TextView detail = text(hint, 15, current ? 0xFFF0B45C : 0xFFC8BBA8, Typeface.NORMAL);
        detail.setSingleLine(true);
        row.addView(detail);
        row.setOnClickListener(v -> action.run());
        row.setOnFocusChangeListener((v, has) -> v.setAlpha(has ? 1f : 0.96f));
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(-1, dp(58));
        params.bottomMargin = dp(4);
        row.setLayoutParams(params);
        return row;
    }

    private StateListDrawable focusBackground() {
        StateListDrawable states = new StateListDrawable();
        GradientDrawable focused = new GradientDrawable();
        focused.setColor(0xFF1C1712);
        focused.setCornerRadius(dp(12));
        focused.setStroke(dp(2), 0xFFF0B45C);
        states.addState(new int[]{android.R.attr.state_focused}, focused);
        GradientDrawable pressed = new GradientDrawable();
        pressed.setColor(0xFF2B2E34);
        pressed.setCornerRadius(dp(12));
        states.addState(new int[]{android.R.attr.state_pressed}, pressed);
        GradientDrawable base = new GradientDrawable();
        base.setColor(0x00000000);
        base.setCornerRadius(dp(12));
        states.addState(new int[]{}, base);
        return states;
    }

    private int dp(float value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }
}
