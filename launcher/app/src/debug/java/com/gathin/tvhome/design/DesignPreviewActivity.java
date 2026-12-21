package com.gathin.tvhome.design;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.util.Log;
import android.view.Gravity;
import android.view.WindowManager;
import android.widget.FrameLayout;
import android.widget.TextView;

import com.gathin.tvhome.core.doc.ThemeDocument;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;

/**
 * Debug builds only: renders a design through the same {@link DesignHost} path as Home and the
 * screensaver, without writing {@code remotif_design}. For screenshots on a real TV:
 *
 * <pre>
 * adb shell am start -n dev.remotif.launcher/com.gathin.tvhome.design.DesignPreviewActivity \
 *     --es design broadsheet [--es surface screensaver]
 * adb shell am start -n dev.remotif.launcher/com.gathin.tvhome.design.DesignPreviewActivity \
 *     --es json 7b22736368656d6156657273696f6e223a312c...
 * </pre>
 *
 * Built-in documents are copied from {@code schema/designs} into the debug assets by Gradle.
 * Starting it again with new extras re-renders in place.
 */
public final class DesignPreviewActivity extends Activity {
    private static final String TAG = "DesignPreview";

    private FrameLayout root;
    private DesignSurface surface;
    private DesignHost host;
    private boolean resumed;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        root = new FrameLayout(this);
        setContentView(root);
        render(getIntent());
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        render(intent);
    }

    private void render(Intent intent) {
        if (host != null) host.release();
        host = null;
        root.removeAllViews();

        String name = intent.getStringExtra("design");
        String hex = intent.getStringExtra("json");
        String surfaceName = "screensaver".equals(intent.getStringExtra("surface")) ? "screensaver" : "home";
        ThemeDocument doc;
        String problem;
        if (hex != null) {
            doc = DesignStore.decode(hex);
            problem = "The json extra is not a valid design (hex of a schemaVersion 1 document).";
        } else {
            String id = name == null ? "broadsheet" : name.trim();
            doc = DesignStore.parse(asset("designs/" + id + ".json"));
            problem = "No valid built-in design \"" + id + "\" in assets/designs.";
        }
        if (doc == null) {
            Log.w(TAG, problem);
            TextView message = new TextView(this);
            message.setText(problem);
            message.setTextSize(22);
            message.setGravity(Gravity.CENTER);
            root.addView(message);
            return;
        }
        surface = new DesignSurface(this);
        root.addView(surface, new FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT));
        host = new DesignHost(this, surface);
        host.show(doc, surfaceName, surfaceName.equals("screensaver"));
        if (resumed) host.start();
    }

    private String asset(String path) {
        try (InputStream in = getAssets().open(path)) {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] buffer = new byte[16 * 1024];
            int read;
            while ((read = in.read(buffer)) != -1) out.write(buffer, 0, read);
            return out.toString(StandardCharsets.UTF_8.name());
        } catch (Exception e) {
            return null;
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        resumed = true;
        if (host != null) host.start();
    }

    @Override
    protected void onPause() {
        super.onPause();
        resumed = false;
        if (host != null) host.stop();
    }

    @Override
    protected void onDestroy() {
        if (host != null) host.release();
        host = null;
        super.onDestroy();
    }
}
