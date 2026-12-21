package com.gathin.tvhome.stream;

import org.junit.Test;
import static org.junit.Assert.*;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

public class FrameQueueTest {
    @Test
    public void preservesReferencesAndBackpressuresProducer() throws Exception {
        StreamActivity.FrameQueue queue = new StreamActivity.FrameQueue();
        for (int i = 0; i < 4; i++) {
            queue.put(new StreamProtocol.Frame(i, 0, StreamProtocol.CODEC_H264, new byte[]{1}));
        }
        CountDownLatch started = new CountDownLatch(1);
        CountDownLatch done = new CountDownLatch(1);
        Thread producer = new Thread(() -> {
            started.countDown();
            try {
                queue.put(new StreamProtocol.Frame(4, 0, StreamProtocol.CODEC_H264, new byte[]{2}));
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            } finally {
                done.countDown();
            }
        });
        producer.start();
        assertTrue(started.await(1, TimeUnit.SECONDS));
        assertFalse(done.await(50, TimeUnit.MILLISECONDS));
        for (int i = 0; i < 4; i++) assertEquals(i, queue.take().ptsUs);
        assertTrue(done.await(1, TimeUnit.SECONDS));
        assertEquals(4, queue.take().ptsUs);
        queue.close();
        assertNull(queue.take());
        producer.join(1000);
    }
}
