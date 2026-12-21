package com.gathin.tvhome;

import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public class NasaBackdropApodPoolTest {
    @Test
    public void fallsBackOnceOnlyAfterEveryApodImageFails() {
        var pool = new NasaBackdrop.ApodPool();
        pool.select(3);

        assertFalse(pool.failed());
        assertFalse(pool.failed());
        assertTrue(pool.failed());
        assertFalse(pool.failed());
    }

    @Test
    public void oneDecodedImageKeepsTheApodPool() {
        var pool = new NasaBackdrop.ApodPool();
        pool.select(3);

        assertFalse(pool.failed());
        pool.succeeded();
        assertFalse(pool.failed());
        assertFalse(pool.failed());
    }
}
