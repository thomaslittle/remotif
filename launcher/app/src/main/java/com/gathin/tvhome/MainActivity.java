package com.gathin.tvhome;

import android.app.Activity;
import android.content.Intent;
import android.database.ContentObserver;
import android.graphics.Color;
import android.graphics.Rect;
import android.graphics.drawable.GradientDrawable;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.provider.Settings;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.animation.AnimationUtils;
import android.view.animation.LayoutAnimationController;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;

import androidx.annotation.NonNull;
import androidx.dynamicanimation.animation.DynamicAnimation;
import androidx.dynamicanimation.animation.SpringAnimation;
import androidx.dynamicanimation.animation.SpringForce;
import androidx.recyclerview.widget.GridLayoutManager;
import androidx.recyclerview.widget.RecyclerView;

import com.gathin.tvhome.core.doc.ThemeDocument;
import com.gathin.tvhome.core.home.HomeLayout;
import com.gathin.tvhome.design.AppliedDesign;
import com.gathin.tvhome.design.DesignHost;
import com.gathin.tvhome.design.DesignStore;
import com.gathin.tvhome.design.DesignSurface;
import com.gathin.tvhome.companion.CompanionActivity;
import com.gathin.tvhome.companion.CompanionService;

import java.util.Arrays;
import java.util.HashMap;
import java.util.Map;

/**
 * tvOS style home: black, a pinned dock row, an app grid, and one glass highlight that springs between tiles.
 */
public class MainActivity extends Activity implements AppAdapter.TileListener {

    /** Tiles per row and dock slots (res/values/config.xml, columns). Set in onCreate. */
    static int COLUMNS = 4;
    private static final long MINUTE_MS = 60_000L;
    private String liveTvPkg;

    private AppAdapter adapter;
    private RecyclerView grid;
    private FrameLayout root;
    private GlassView glass;
    private View ambient;
    private TextView heroName;
    private GradientDrawable ambientGlow;
    private int ambientColor;
    private boolean heroShown;
    private TextView greeting;
    private TextView btnWifi;
    private TextView homeNotice;
    private View modules;
    private View quoteCard;
    private QuotePanel quotePanel;
    private LiveCards liveCards;
    private WeatherPanel weather;
    private UsagePanel usage;
    private SpringAnimation springX, springY;
    private float glassTargetX, glassTargetY;
    private boolean glassShown;
    private int lastFocused = 0;
    private float density;

    private final Handler handler = new Handler(Looper.getMainLooper());
    private DesignSurface designSurface;
    private DesignHost designHost;
    private ContentObserver designObserver;
    private ContentObserver optionsObserver;
    private AppliedDesign.Listener designListener;
    /** Native root children's visibility while a design covers them. */
    private final Map<View, Integer> nativeVisibility = new HashMap<>();
    private boolean resumed;
    private final com.gathin.tvhome.core.home.HomeBack homeBack=new com.gathin.tvhome.core.home.HomeBack();
    private boolean nativeRunning;
    /** The launcher in front, for the companion's launcher-only D-pad and key routing. */
    private static volatile MainActivity current;

    /** True while Remotif itself is the screen in front. */
    public static boolean isForeground() {
        MainActivity activity = current;
        return activity != null && activity.resumed;
    }

    /**
     * Delivers one D-pad/OK/Back key to the launcher that is in front. Returns false when another
     * app owns the screen: the companion never injects input into other apps.
     */
    public static boolean dispatchRemoteKey(int keyCode) {
        MainActivity activity = current;
        if (activity == null || !activity.resumed) return false;
        Runnable deliver = () -> {
            View decor = activity.getWindow().getDecorView();
            long now = SystemClock.uptimeMillis();
            decor.dispatchKeyEvent(new KeyEvent(now, now, KeyEvent.ACTION_DOWN, keyCode, 0));
            decor.dispatchKeyEvent(new KeyEvent(now, now + 12, KeyEvent.ACTION_UP, keyCode, 0));
        };
        if (Looper.myLooper() == Looper.getMainLooper()) {
            deliver.run();
            return true;
        }
        java.util.concurrent.CountDownLatch done = new java.util.concurrent.CountDownLatch(1);
        activity.runOnUiThread(() -> {
            try {
                deliver.run();
            } finally {
                done.countDown();
            }
        });
        try {
            return done.await(1, java.util.concurrent.TimeUnit.SECONDS);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            return false;
        }
    }
    /** Re-checks the Home button service whenever Android changes the accessibility settings. */
    private final ContentObserver homeButtonObserver = new ContentObserver(handler) {
        @Override
        public void onChange(boolean selfChange) {
            updateHomeNotice();
        }
    };

    private final Runnable minuteTick = new Runnable() {
        @Override
        public void run() {
            updateGreeting();
            updateWifiLabel();
            handler.postDelayed(this, MINUTE_MS);
        }
    };

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        setContentView(R.layout.activity_main);
        density = getResources().getDisplayMetrics().density;
        COLUMNS = Math.max(1, getResources().getInteger(R.integer.columns));
        liveTvPkg = getString(R.string.live_tv_package).trim();

        root = findViewById(R.id.root);
        glass = findViewById(R.id.glass);
        ambient = findViewById(R.id.ambient);
        heroName = findViewById(R.id.heroName);
        ambientGlow = new GradientDrawable();
        ambient.setBackground(ambientGlow);
        greeting = findViewById(R.id.greeting);
        btnWifi = findViewById(R.id.btnWifi);
        homeNotice = findViewById(R.id.homeNotice);

        grid = findViewById(R.id.grid);
        grid.setLayoutManager(new GridLayoutManager(this, COLUMNS));
        grid.setHasFixedSize(true);
        grid.setItemAnimator(null);
        grid.addItemDecoration(new DockDecoration(COLUMNS, density));
        grid.setLayoutAnimation(new LayoutAnimationController(
                AnimationUtils.loadAnimation(this, R.anim.tile_enter), 0.06f));
        adapter = new AppAdapter(this, this, COLUMNS);
        grid.setAdapter(adapter);

        // tvOS layout: push the dock row to the bottom of the screen; the grid hides below until you press Down.
        grid.addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) -> {
            int h = b - t;
            int dockRow = (int) ((145 + 6 + 12) * density);   // item height plus DockDecoration offsets
            int want = Math.max(0, h - dockRow - (int) (30 * density));
            if (grid.getPaddingTop() != want) {
                grid.setPadding(grid.getPaddingLeft(), want, grid.getPaddingRight(), grid.getPaddingBottom());
            }
            positionModules();
        });

        // Keep the glass glued to its tile while the grid scrolls.
        grid.addOnScrollListener(new RecyclerView.OnScrollListener() {
            @Override
            public void onScrolled(@NonNull RecyclerView rv, int dx, int dy) {
                if (!glassShown) return;
                glassTargetY -= dy;
                if (springY.isRunning()) springY.animateToFinalPosition(glassTargetY);
                else glass.setTranslationY(glassTargetY);
                if (heroShown) positionModules();
            }

            @Override
            public void onScrollStateChanged(@NonNull RecyclerView rv, int state) {
                if (state == RecyclerView.SCROLL_STATE_IDLE) positionModules();
            }
        });

        // Liquid feel: soft springs on the highlight's position.
        springX = new SpringAnimation(glass, DynamicAnimation.TRANSLATION_X);
        springY = new SpringAnimation(glass, DynamicAnimation.TRANSLATION_Y);
        for (SpringAnimation s : new SpringAnimation[]{springX, springY}) {
            s.setSpring(new SpringForce().setStiffness(260f).setDampingRatio(0.58f));
        }

        View btnInputs = findViewById(R.id.btnInputs);
        View btnSettings = findViewById(R.id.btnSettings);
        btnInputs.setOnClickListener(v -> SystemActions.showInputs(this, v));
        btnWifi.setOnClickListener(v -> SystemActions.openWifi(this));
        btnSettings.setOnClickListener(v -> SystemActions.openSettings(this));
        View btnPhone = findViewById(R.id.btnPhone);
        if (btnPhone != null) {
            btnPhone.setOnClickListener(v -> startActivity(new Intent(this, CompanionActivity.class)));
        }

        // Keep focus on the top bar at its ends and at the top: Android's focus finder would otherwise
        // jump to a tile far below when there is nothing in that direction.
        View.OnKeyListener pillKeys = (v, keyCode, event) -> {
            if (event.getAction() != KeyEvent.ACTION_DOWN) return false;
            if (keyCode == KeyEvent.KEYCODE_DPAD_UP) return true;
            if (keyCode == KeyEvent.KEYCODE_DPAD_LEFT && v.getId() == R.id.btnInputs) return true;
            return keyCode == KeyEvent.KEYCODE_DPAD_RIGHT && v.getId() == R.id.btnSettings;
        };
        btnInputs.setOnKeyListener(pillKeys);
        btnWifi.setOnKeyListener(pillKeys);
        btnSettings.setOnKeyListener(pillKeys);

        // Hide the glass when focus leaves the tiles.
        getWindow().getDecorView().getViewTreeObserver().addOnGlobalFocusChangeListener((oldF, newF) -> {
            boolean onTile = newF != null && newF.getId() == R.id.card;
            if (!onTile) hideGlass();
        });

        // Home-screen panels are stacked above the dock on the right (config.xml).
        modules = findViewById(R.id.modules);
        View weatherCard = findViewById(R.id.weatherCard);
        View clockCard = findViewById(R.id.clockCard);
        if (!getResources().getBoolean(R.bool.show_clock)) clockCard.setVisibility(View.GONE);
        weather = new WeatherPanel(weatherCard);
        View usageCard = findViewById(R.id.usageCard);
        if (!getResources().getBoolean(R.bool.show_usage)) usageCard.setVisibility(View.GONE);
        usage = new UsagePanel(usageCard,
                getString(R.string.usage_host),
                getResources().getInteger(R.integer.usage_port));
        quoteCard = findViewById(R.id.quoteCard);
        if (!getResources().getBoolean(R.bool.show_quote)) quoteCard.setVisibility(View.GONE);
        quotePanel = new QuotePanel(quoteCard);
        quotePanel.show(getString(R.string.quote_text), getString(R.string.quote_attribution));
        liveCards = new LiveCards(this);
        ((LinearLayout) modules).setGravity(Gravity.END);
        ((LinearLayout) modules).addView(liveCards, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        // Existing panels keep their original width when live cards need multiple columns.
        for (View panel : new View[]{weatherCard, clockCard, usageCard, quoteCard}) {
            LinearLayout.LayoutParams params = (LinearLayout.LayoutParams) panel.getLayoutParams();
            params.width = Math.round(364 * density);
            params.gravity = Gravity.END;
            panel.setLayoutParams(params);
        }
        applyLiveLayout();
        modules.addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) -> positionModules());

        // Home 5 designs render above the native Home, under the Home button notice.
        designSurface = new DesignSurface(this);
        designSurface.setVisibility(View.GONE);
        root.addView(designSurface, root.indexOfChild(homeNotice), new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
    }

    /** Apply one validated live configuration, starting from compiled defaults for reliable undo. */
    private void applyLiveLayout() {
        HomeLayout layout = HomeLayout.decode(
                Settings.Global.getString(getContentResolver(), HomeLayout.SETTING));
        weather.configureFromSettings(this);
        root.setBackgroundColor(Color.BLACK);
        adapter.useFavourites(Arrays.asList(getResources().getStringArray(R.array.dock_apps)));
        quoteCard.setVisibility(getResources().getBoolean(R.bool.show_quote) ? View.VISIBLE : View.GONE);
        quotePanel.show(getString(R.string.quote_text), getString(R.string.quote_attribution));
        findViewById(R.id.leftBlock).setVisibility(View.VISIBLE);
        findViewById(R.id.clockCard).setVisibility(
                getResources().getBoolean(R.bool.show_clock) ? View.VISIBLE : View.GONE);
        liveCards.show(layout == null ? null : layout.cards);
        if (layout == null) {
            modules.post(this::positionModules);
            return;
        }
        if (layout.homeColor != null) {
            try {
                root.setBackgroundColor(Color.parseColor(layout.homeColor));
            } catch (IllegalArgumentException ignored) {
                root.setBackgroundColor(Color.BLACK);
            }
        }
        if (layout.dock != null) adapter.useFavourites(layout.dock);
        if (Boolean.TRUE.equals(layout.showQuote)) {
            quoteCard.setVisibility(View.VISIBLE);
            quotePanel.show(layout.quote == null ? "" : layout.quote,
                    layout.quoteBy == null ? "" : layout.quoteBy);
        } else if (Boolean.FALSE.equals(layout.showQuote)) {
            quoteCard.setVisibility(View.GONE);
        }
        if (Boolean.FALSE.equals(layout.showClock)) {
            // Keep header geometry so hiding the clock cannot move the dock or top controls.
            findViewById(R.id.leftBlock).setVisibility(View.INVISIBLE);
            findViewById(R.id.clockCard).setVisibility(View.GONE);
        }
        modules.post(this::positionModules);
    }

    /** Parks the panel stack just above the dock, right-aligned with the top bar pills. */
    private void positionModules() {
        if (modules == null || liveCards == null) return;
        float bottom = screenTopInRoot(grid) + grid.getPaddingTop() - 10 * density;
        float dockTop = -1;
        RecyclerView.ViewHolder dock = grid.findViewHolderForAdapterPosition(0);
        if (dock != null) {
            View card = dock.itemView.findViewById(R.id.card);
            // Screen coordinates include RecyclerView scrolling and entrance translations.
            // Remove only the card's focus-scale offset so changing focus cannot shift the panels.
            dockTop = screenTopInRoot(card) + card.getPivotY() * (card.getScaleY() - 1);
            bottom = dockTop - 26 * density;
        }
        float top = 26 * density;
        // Belt and braces: if the panels ever outgrow the gap between the top bar and the dock,
        // they stop under the pills rather than drawing over them.
        View topBar = findViewById(R.id.btnInputs);
        if (topBar != null && topBar.getHeight() > 0) {
            top = screenTopInRoot(topBar) + topBar.getHeight() + 12 * density;
        }
        int nativeHeight = 0;
        LinearLayout stack = (LinearLayout) modules;
        for (int i = 0; i < stack.getChildCount(); i++) {
            View child = stack.getChildAt(i);
            if (child == liveCards || child.getVisibility() == View.GONE) continue;
            LinearLayout.LayoutParams params = (LinearLayout.LayoutParams) child.getLayoutParams();
            nativeHeight += child.getMeasuredHeight() + params.topMargin + params.bottomMargin;
        }
        LinearLayout.LayoutParams cardsParams = (LinearLayout.LayoutParams) liveCards.getLayoutParams();
        int cardGap = nativeHeight == 0 ? 0 : Math.round(12 * density);
        if (cardsParams.topMargin != cardGap) {
            cardsParams.topMargin = cardGap;
            liveCards.setLayoutParams(cardsParams);
        }
        boolean wide = liveCards.getVisibility() == View.VISIBLE && liveCards.usesColumns();
        float heroSize = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, wide ? 24 : 48,
                getResources().getDisplayMetrics());
        if (heroName.getTextSize() != heroSize) heroName.setTextSize(TypedValue.COMPLEX_UNIT_PX, heroSize);
        float labelHeight = heroName.getPaint().getFontMetrics().descent
                - heroName.getPaint().getFontMetrics().ascent;
        if (wide) {
            // Expanded cards share the left side with the app label: reserve a separate label row.
            heroName.setY(bottom - labelHeight);
            bottom -= labelHeight + 12 * density;
        } else if (heroShown && dockTop >= 0) {
            heroName.setY(dockTop - 40 * density - labelHeight);
        }
        liveCards.fit((int) (bottom - top - nativeHeight - cardGap));
        int width = liveCards.getVisibility() == View.VISIBLE
                ? Math.max(1, root.getWidth() - Math.round(112 * density)) : Math.round(364 * density);
        ViewGroup.LayoutParams params = modules.getLayoutParams();
        if (params.width != width) {
            params.width = width;
            modules.setLayoutParams(params);
        }
        float y = Math.max(top, bottom - modules.getHeight());
        modules.setTranslationY(y - modules.getTop());
    }

    private float screenTopInRoot(View view) {
        int[] location = new int[2];
        int[] origin = new int[2];
        view.getLocationOnScreen(location);
        root.getLocationOnScreen(origin);
        return location[1] - origin[1];
    }

    @Override
    protected void onResume() {
        super.onResume();
        homeBack.resumed(SystemClock.uptimeMillis());
        com.gathin.tvhome.companion.PreviewCapture.attach(this);
        current = this;
        LauncherForeground.resumed = true;
        resumed = true;
        getContentResolver().registerContentObserver(
                Settings.Secure.getUriFor(Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES), false, homeButtonObserver);
        getContentResolver().registerContentObserver(
                Settings.Secure.getUriFor(Settings.Secure.ACCESSIBILITY_ENABLED), false, homeButtonObserver);
        designObserver = DesignStore.observe(this, handler, this::onDesignChanged);
        optionsObserver = com.gathin.tvhome.design.TvOptions.observe(this, handler, this::onDesignChanged);
        designListener = this::onDesignChanged;
        AppliedDesign.addListener(designListener);
        HomeButtonGuard.ensureOn(this);
        updateHomeNotice();
        ThemeDocument design = AppliedDesign.resolve(this);
        if (design != null) {
            showDesign(design);
        } else {
            hideDesign();
            resumeNative();
        }
        // A person who switched the companion on expects it after a reboot or an update.
        CompanionService.startIfEnabled(this);
    }

    /** The v4 Home's resume: panels, live layout, apps and the focused tile. */
    private void resumeNative() {
        nativeRunning = true;
        glassShown = false;
        glass.setAlpha(0f);
        heroShown = false;
        heroName.setAlpha(0f);
        ambient.setAlpha(0f);
        modules.setAlpha(0f);
        usage.start();
        applyLiveLayout();
        weather.start();
        adapter.reload();
        grid.scheduleLayoutAnimation();
        updateGreeting();
        updateWifiLabel();
        handler.postDelayed(minuteTick, MINUTE_MS);

        // Return to the tile we left from, or the first one.
        grid.post(() -> {
            View focused = getCurrentFocus();
            if (focused != null && grid.findContainingViewHolder(focused) != null) return;
            focusTile(lastFocused);
        });
    }

    @Override
    protected void onPause() {
        com.gathin.tvhome.companion.PreviewCapture.detach(this);
        super.onPause();
        if (current == this) current = null;
        LauncherForeground.resumed = false;
        LauncherForeground.pausedAt = SystemClock.elapsedRealtime();
        resumed = false;
        getContentResolver().unregisterContentObserver(homeButtonObserver);
        DesignStore.unobserve(this, designObserver);
        designObserver = null;
        DesignStore.unobserve(this, optionsObserver);
        optionsObserver = null;
        AppliedDesign.removeListener(designListener);
        designListener = null;
        if (designHost != null) designHost.stop();
        pauseNative();
    }

    private void pauseNative() {
        if (!nativeRunning) return;
        nativeRunning = false;
        handler.removeCallbacks(minuteTick);
        weather.stop();
        usage.stop();
    }

    @Override
    protected void onDestroy() {
        if (current == this) current = null;
        if (designHost != null) designHost.release();
        designHost = null;
        super.onDestroy();
    }

    // ---- designs (Home 5) ------------------------------------------------------------------------

    /** The applied design changed (settings or the companion): switch or re-render now. */
    private void onDesignChanged() {
        if (!resumed) return;
        ThemeDocument design = AppliedDesign.resolve(this);
        if (design != null) {
            showDesign(design);
        } else if (designHost != null) {
            hideDesign();
            resumeNative();
        }
    }

    /** Full-screen design instead of the native views; re-renders only when the document changed. */
    private String shownOptions;

    private void showDesign(ThemeDocument design) {
        pauseNative();
        if (designHost == null) {
            designHost = new DesignHost(this, designSurface);
            nativeVisibility.clear();
            for (int i = 0; i < root.getChildCount(); i++) {
                View child = root.getChildAt(i);
                if (child == designSurface || child == homeNotice) continue;
                nativeVisibility.put(child, child.getVisibility());
                child.setVisibility(View.GONE);
            }
            designSurface.setVisibility(View.VISIBLE);
        }
        // A changed TV option (panel: units, clock, feeds) re-renders the same document.
        String options = com.gathin.tvhome.design.TvOptions.stamp(this);
        if (designHost.current() != design || !options.equals(shownOptions)) {
            shownOptions = options;
            designHost.show(design, "home", false);
        }
        designHost.start();
    }

    /** Back to the native Home exactly as v4 left it. */
    private void hideDesign() {
        if (designHost == null) return;
        designHost.release();
        designHost = null;
        designSurface.setVisibility(View.GONE);
        for (Map.Entry<View, Integer> entry : nativeVisibility.entrySet()) {
            entry.getKey().setVisibility(entry.getValue());
        }
        nativeVisibility.clear();
    }

    /** The remote's Search key opens the Remotif panel from any Home look. */
    @Override
    public boolean dispatchKeyEvent(KeyEvent event) {
        if (event.getKeyCode() == KeyEvent.KEYCODE_SEARCH) {
            if (event.getAction() == KeyEvent.ACTION_UP) com.gathin.tvhome.panel.PanelActivity.open(this);
            return true;
        }
        return super.dispatchKeyEvent(event);
    }

    @Override
    public void onBackPressed() {
        // Child views/dialogs get Back first. A design detail also owns gesture-style Back.
        if (designHost != null && designHost.handleBack()) return;
        boolean homeRoot=resumed && hasWindowFocus() && !isFinishing() && !isDestroyed();
        if (!homeBack.request(SystemClock.uptimeMillis(),homeRoot)) return;
        if (!Screensaver.start(this)) homeBack.failed();
    }

    // ---- glass highlight -------------------------------------------------------------------------

    @Override
    public void onTileFocused(int position, View card) {
        lastFocused = position;
        // Tile rect in root coordinates, using layout positions (ignores the scale animation).
        Rect r = new Rect(0, 0, card.getWidth(), card.getHeight());
        root.offsetDescendantRectToMyCoords(card, r);
        float pad = 6f * density;        // matches GlassView's glow inset
        float w = card.getWidth() * AppAdapter.FOCUS_SCALE + 2 * pad;
        float h = card.getHeight() * AppAdapter.FOCUS_SCALE + 2 * pad;
        float x = r.exactCenterX() - w / 2f;
        float y = r.exactCenterY() - h / 2f;

        ViewGroup.LayoutParams lp = glass.getLayoutParams();
        if (lp.width != (int) w || lp.height != (int) h) {
            lp.width = (int) w;
            lp.height = (int) h;
            glass.setLayoutParams(lp);
            glass.setRadius(getResources().getDimension(R.dimen.theme_radius_tile) * AppAdapter.FOCUS_SCALE + pad);
        }
        glassTargetX = x;
        glassTargetY = y;
        if (!glassShown) {
            springX.cancel();
            springY.cancel();
            glass.setTranslationX(x);
            glass.setTranslationY(y);
            glass.animate().alpha(1f).setDuration(180).start();
            glassShown = true;
        } else {
            springX.animateToFinalPosition(x);
            springY.animateToFinalPosition(y);
        }
        View item = (View) card.getParent();
        if (position < COLUMNS) {
            // Dock: park it at the bottom of the screen and show the top shelf for this app.
            int decoratedTop = item.getTop() - (int) (6 * density);
            int dy = decoratedTop - grid.getPaddingTop();
            if (Math.abs(dy) > 1) grid.smoothScrollBy(0, dy);
            showHero(position);
        } else {
            hideHero();
            // Scroll just enough so the whole glass (not only the tile) is visible.
            Rect want = new Rect(0, -(int) pad * 2, item.getWidth(), item.getHeight() + (int) pad);
            grid.requestChildRectangleOnScreen(item, want, false);
        }
    }

    // ---- top shelf -------------------------------------------------------------------------------

    private void showHero(int position) {
        String label = adapter.labelAt(position);
        int color = adapter.ambientColorAt(position);
        boolean changed = !label.contentEquals(heroName.getText());

        if (!heroShown) {
            heroName.setText(label);
            heroName.setTranslationX(0f);
            heroName.animate().alpha(1f).setDuration(260).start();
            setAmbient(color);
            ambient.animate().alpha(1f).setDuration(600).start();
            modules.animate().alpha(1f).setDuration(600).start();
            heroShown = true;
        } else if (changed) {
            heroName.animate().alpha(0f).translationX(-12 * density).setDuration(120).withEndAction(() -> {
                heroName.setText(label);
                positionModules();
                heroName.setTranslationX(12 * density);
                heroName.animate().alpha(1f).translationX(0f).setDuration(200).start();
            }).start();
            if (color != ambientColor) {
                ambient.animate().alpha(0.35f).setDuration(200).withEndAction(() -> {
                    setAmbient(color);
                    ambient.animate().alpha(1f).setDuration(500).start();
                }).start();
            }
        }
        positionModules();
    }

    private void setAmbient(int color) {
        ambientColor = color;
        int c = color & 0x00FFFFFF;
        ambientGlow.setColor(0x26000000 | c);
    }

    private void hideHero() {
        if (!heroShown) return;
        heroShown = false;
        heroName.animate().alpha(0f).setDuration(160).start();
        ambient.animate().alpha(0f).setDuration(300).start();
        modules.animate().alpha(0f).setDuration(300).start();
    }

    private void hideGlass() {
        if (!glassShown) return;
        glassShown = false;
        glass.animate().alpha(0f).setDuration(160).start();
    }

    // ---- navigation ------------------------------------------------------------------------------

    @Override
    public boolean onTileVerticalKey(int position, int keyCode) {
        int count = adapter.getItemCount();
        int target;
        if (keyCode == KeyEvent.KEYCODE_DPAD_UP) {
            if (position < COLUMNS) return false;          // dock row: let focus move to the top bar
            target = position - COLUMNS;
        } else {
            int lastRowStart = ((count - 1) / COLUMNS) * COLUMNS;
            if (position >= lastRowStart) return true;     // already on the last row: stay put
            target = Math.min(position + COLUMNS, count - 1);
        }
        focusTile(target);
        return true;
    }

    private void focusTile(int position) {
        if (adapter.getItemCount() == 0) return;
        final int pos = Math.max(0, Math.min(position, adapter.getItemCount() - 1));
        RecyclerView.ViewHolder vh = grid.findViewHolderForAdapterPosition(pos);
        if (vh != null) {
            vh.itemView.findViewById(R.id.card).requestFocus();
            return;
        }
        // Not laid out yet: scroll there, then focus once the scroll settles.
        grid.addOnScrollListener(new RecyclerView.OnScrollListener() {
            @Override
            public void onScrollStateChanged(@NonNull RecyclerView rv, int newState) {
                if (newState != RecyclerView.SCROLL_STATE_IDLE) return;
                rv.removeOnScrollListener(this);
                RecyclerView.ViewHolder h = rv.findViewHolderForAdapterPosition(pos);
                View target = h != null ? h.itemView.findViewById(R.id.card) : rv.getChildAt(0);
                if (target != null) target.requestFocus();
            }
        });
        grid.smoothScrollToPosition(pos);
    }

    // ---- top bar ---------------------------------------------------------------------------------

    /** Shows a quiet heads-up when the Home button service is off and we could not turn it back on. */
    private void updateHomeNotice() {
        homeNotice.setVisibility(HomeButtonGuard.isOn(this) ? View.GONE : View.VISIBLE);
    }

    private void updateGreeting() {
        greeting.setText(Greeting.now());
    }

    /** Shows the Wi-Fi network name on the button when we can read it, otherwise the connection type. */
    private void updateWifiLabel() {
        btnWifi.setText(SystemActions.networkLabel(this));
    }

}
