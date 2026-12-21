package com.gathin.tvhome.design;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;

import org.junit.Test;

public class ZonePlaceTest {
    @Test
    public void listedZonesResolveToTheirCity() {
        assertEquals("New York", ZonePlace.forZone("America/New_York").name);
        assertEquals(-33.8688, ZonePlace.forZone("Australia/Sydney").latitude, 1e-4);
    }

    @Test
    public void unknownZonesHaveNoPlace() {
        assertNull(ZonePlace.forZone("Etc/UTC"));
        assertNull(ZonePlace.forZone(null));
    }
}
