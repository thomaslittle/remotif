package com.gathin.tvhome.stream;

import android.media.AudioAttributes;
import android.media.AudioFormat;
import android.media.AudioTrack;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicReference;

/** Silent hardware A/V-sync clock for the TV's tunneled video plane. */
final class TunnelClock implements AutoCloseable {
    private static final int RATE = 48000;
    private static final int FRAME_BYTES = 4;
    private final AudioTrack track;
    private final AtomicBoolean running = new AtomicBoolean();
    private Thread writer;
    private final AtomicReference<String> failure = new AtomicReference<>();

    TunnelClock() throws IOException {
        track = new AudioTrack.Builder()
                .setAudioAttributes(new AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_MEDIA)
                        .setContentType(AudioAttributes.CONTENT_TYPE_MOVIE)
                        .setFlags(AudioAttributes.FLAG_HW_AV_SYNC).build())
                .setAudioFormat(new AudioFormat.Builder().setSampleRate(RATE)
                        .setChannelMask(AudioFormat.CHANNEL_OUT_STEREO)
                        .setEncoding(AudioFormat.ENCODING_PCM_16BIT).build())
                .setTransferMode(AudioTrack.MODE_STREAM)
                .setBufferSizeInBytes(Math.max(19200, AudioTrack.getMinBufferSize(RATE,
                        AudioFormat.CHANNEL_OUT_STEREO, AudioFormat.ENCODING_PCM_16BIT)))
                .build();
        if (track.getState() != AudioTrack.STATE_INITIALIZED) {
            track.release();
            throw new IOException("hardware presentation clock could not initialize");
        }
        track.setVolume(0f);
    }

    int sessionId() { return track.getAudioSessionId(); }

    void start() {
        running.set(true);
        track.play();
        writer = new Thread(() -> {
            ByteBuffer silence = ByteBuffer.allocateDirect(480 * FRAME_BYTES);
            long frames = 0;
            try {
                while (running.get()) {
                    silence.clear();
                    int count = track.write(silence, silence.remaining(), AudioTrack.WRITE_BLOCKING,
                            frames * 1000000000L / RATE);
                    if (count <= 0) {
                        if (running.get()) failure.set("presentation clock write failed: " + count);
                        break;
                    }
                    frames += count / FRAME_BYTES;
                }
            } catch (RuntimeException error) {
                if (running.get()) failure.set("presentation clock failed: " + error.getMessage());
            }
        }, "remotif-video-clock");
        writer.start();
    }

    void check() throws IOException {
        if (failure.get() != null) throw new IOException(failure.get());
    }

    @Override public void close() {
        running.set(false);
        track.pause();
        track.flush();
        track.stop();
        if (writer != null) {
            try { writer.join(1000); }
            catch (InterruptedException error) { Thread.currentThread().interrupt(); }
        }
        track.release();
    }
}
