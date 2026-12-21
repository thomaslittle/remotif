package com.gathin.tvhome.companion;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.os.Build;
import android.os.IBinder;
import android.util.Log;

import com.gathin.tvhome.R;

/**
 * Keeps the companion listening while the person watches something else.
 *
 * <p>The server is only up when the person switched it on in the TV's Phone screen. The
 * notification is the visible reminder, and stopping the service closes the listener and revokes
 * nothing (tokens stay valid for the next start, which is what makes a reconnect work).
 */
public class CompanionService extends Service {
    private static final String TAG = "CompanionService";
    private static final String CHANNEL = "remotif_companion";
    private static final int NOTIFICATION_ID = 41;
    public static final String ACTION_START = "com.gathin.tvhome.companion.START";
    public static final String ACTION_STOP = "com.gathin.tvhome.companion.STOP";

    public static void start(Context context) {
        Intent intent = new Intent(context, CompanionService.class).setAction(ACTION_START);
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                context.startForegroundService(intent);
            } else {
                context.startService(intent);
            }
        } catch (RuntimeException e) {
            Log.w(TAG, "could not start the companion service", e);
        }
    }

    public static void stop(Context context) {
        Intent intent = new Intent(context, CompanionService.class).setAction(ACTION_STOP);
        try {
            context.startService(intent);
        } catch (RuntimeException e) {
            Log.w(TAG, "could not stop the companion service", e);
        }
    }

    /** Starts the listener only when the person left it on. */
    public static void startIfEnabled(Context context) {
        if (CompanionRuntime.enabled(context) && !CompanionRuntime.running()) start(context);
    }

    @Override
    public void onCreate() {
        super.onCreate();
        createChannel();
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        String action = intent == null ? ACTION_START : intent.getAction();
        if (ACTION_STOP.equals(action)) {
            CompanionRuntime.setEnabled(this, false);
            CompanionRuntime.stop();
            stopForeground(true);
            stopSelf();
            return START_NOT_STICKY;
        }
        CompanionRuntime.setEnabled(this, true);
        try {
            int port = CompanionRuntime.start(this);
            startForeground(NOTIFICATION_ID, notification(
                    "Phone companion is on",
                    CompanionRuntime.baseUrl(this) + " · code on the TV"));
            Log.i(TAG, "companion listening on port " + port);
        } catch (Exception e) {
            Log.e(TAG, "companion did not start", e);
            startForeground(NOTIFICATION_ID, notification(
                    "Phone companion could not start", String.valueOf(e.getMessage())));
        }
        return START_STICKY;
    }

    @Override
    public void onDestroy() {
        CompanionRuntime.stop();
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    private void createChannel() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return;
        NotificationManager manager = getSystemService(NotificationManager.class);
        if (manager == null) return;
        NotificationChannel channel = new NotificationChannel(
                CHANNEL, "Phone companion", NotificationManager.IMPORTANCE_LOW);
        channel.setDescription("Keeps the TV reachable by a paired phone on the same network.");
        channel.setShowBadge(false);
        manager.createNotificationChannel(channel);
    }

    private Notification notification(String title, String text) {
        Intent open = new Intent(this, CompanionActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TOP);
        PendingIntent pending = PendingIntent.getActivity(this, 0, open,
                PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        Notification.Builder builder = Build.VERSION.SDK_INT >= Build.VERSION_CODES.O
                ? new Notification.Builder(this, CHANNEL)
                : new Notification.Builder(this);
        return builder
                .setContentTitle(title)
                .setContentText(text)
                .setSmallIcon(R.drawable.ic_remotif)
                .setContentIntent(pending)
                .setOngoing(true)
                .build();
    }
}
