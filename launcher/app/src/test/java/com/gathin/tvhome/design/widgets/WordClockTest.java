package com.gathin.tvhome.design.widgets;

import static org.junit.Assert.assertEquals;

import org.junit.Test;

public class WordClockTest {
    @Test
    public void onTheHour() {
        assertEquals("IT IS TEN O’CLOCK", WordClock.phrase(10, 0));
        assertEquals("IT IS TWELVE O’CLOCK", WordClock.phrase(0, 0));
        assertEquals("IT IS TWELVE O’CLOCK", WordClock.phrase(12, 2));
    }

    @Test
    public void pastTheHour() {
        assertEquals("IT IS FIVE MINUTES PAST TEN", WordClock.phrase(10, 5));
        assertEquals("IT IS TEN MINUTES PAST TEN", WordClock.phrase(10, 10));
        assertEquals("IT IS QUARTER PAST TEN", WordClock.phrase(10, 15));
        assertEquals("IT IS TWENTY MINUTES PAST TEN", WordClock.phrase(10, 20));
        assertEquals("IT IS TWENTY FIVE MINUTES PAST TEN", WordClock.phrase(22, 25));
        assertEquals("IT IS HALF PAST TEN", WordClock.phrase(10, 30));
    }

    @Test
    public void toTheNextHour() {
        assertEquals("IT IS TWENTY FIVE MINUTES TO ELEVEN", WordClock.phrase(10, 35));
        assertEquals("IT IS TWENTY MINUTES TO ELEVEN", WordClock.phrase(10, 40));
        assertEquals("IT IS QUARTER TO ELEVEN", WordClock.phrase(10, 45));
        assertEquals("IT IS TEN MINUTES TO ONE", WordClock.phrase(12, 50));
        assertEquals("IT IS FIVE MINUTES TO TWELVE", WordClock.phrase(23, 55));
    }

    @Test
    public void roundsToTheNearestFiveMinutes() {
        assertEquals(WordClock.phrase(10, 20), WordClock.phrase(10, 22));
        assertEquals(WordClock.phrase(10, 25), WordClock.phrase(10, 23));
        assertEquals("IT IS ELEVEN O’CLOCK", WordClock.phrase(10, 58));
        assertEquals("IT IS TWELVE O’CLOCK", WordClock.phrase(23, 58));
    }

    @Test
    public void minuteAndHourWordsAreDistinct() {
        // TEN as minutes is word 3, TEN as the hour is word 19.
        boolean[] lit = WordClock.lit(10, 10);
        assertEquals(true, lit[3]);
        assertEquals(true, lit[19]);
        boolean[] noon = WordClock.lit(12, 10);
        assertEquals(true, noon[3]);
        assertEquals(false, noon[19]);
    }
}
