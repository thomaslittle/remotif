package com.gathin.tvhome.core.doc;
import com.google.gson.*;
import java.util.*;
import org.junit.jupiter.api.Test;
import static org.junit.jupiter.api.Assertions.*;
class SoundBindingsTest {
    private final Map<String,String> defaults=Map.of("open","shatter","select","click","focus","tick");
    private JsonObject sounds(String s) { return JsonParser.parseString(s).getAsJsonObject(); }
    @Test void widgetOverridesGlobalButOtherWidgetsKeepTheirSound() {
        var s=sounds("{events:{open:'chime'},widgets:{weather:{open:{wave:'noise'}}}}");
        assertEquals("noise",SoundBindings.entry(s,"open","weather",defaults).getAsJsonObject().get("wave").getAsString());
        assertEquals("chime",SoundBindings.entry(s,"open","news",defaults).getAsString());
        assertEquals("shatter",SoundBindings.entry(sounds("{}"),"open","weather",defaults).getAsString());
    }
    @Test void explicitSilenceDoesNotFallThrough() {
        var s=sounds("{events:{open:'chime'},widgets:{weather:{open:'none'},clock:{open:null}}}");
        assertEquals("none",SoundBindings.entry(s,"open","weather",defaults).getAsString());
        assertTrue(SoundBindings.entry(s,"open","clock",defaults).isJsonNull());
        assertEquals("none",SoundBindings.entry(sounds("{set:'none'}"),"open","news",defaults).getAsString());
    }
    @Test void preloadKeysAreDistinctAndOnlySupportedEventsAreIncluded() {
        var s=sounds("{widgets:{'weather/a':{open:'chime',surprise:'tick'},clock:{open:'pop'}}}");
        var entries=SoundBindings.entries(s,defaults);
        assertEquals(8,entries.size());
        assertEquals("chime",entries.get(SoundBindings.key("open","weather/a")).getAsString());
        assertEquals("pop",entries.get(SoundBindings.key("open","clock")).getAsString());
        assertNotEquals(SoundBindings.key("open",null),SoundBindings.key("open","weather/a"));
        assertEquals("open",SoundBindings.event(SoundBindings.key("open","weather@a")));
    }
    @Test void customOpenSuppressesImplicitGlobalSelectOnly() {
        assertTrue(SoundBindings.suppressSelect(sounds("{widgets:{weather:{open:'thud'}}}"),"weather"));
        assertFalse(SoundBindings.suppressSelect(sounds("{widgets:{weather:{open:'thud',select:'click'}}}"),"weather"));
        assertFalse(SoundBindings.suppressSelect(sounds("{events:{open:'thud'}}"),"weather"));
    }
    @Test void malformedScopesAndNullConfigurationUseDefaults() {
        assertEquals("shatter",SoundBindings.entry(null,"open","weather",defaults).getAsString());
        assertEquals("click",SoundBindings.entry(sounds("{widgets:{weather:42},events:5}"),"select","weather",defaults).getAsString());
        assertEquals("none",SoundBindings.entry(null,"unknown",null,defaults).getAsString());
    }
    @Test void firstWidgetAssignmentPreservesImplicitGlobalBehavior() {
        var s=sounds("{set:'inherit',widgets:{weather:{open:'thud'}}}");
        var automatic=SoundBindings.fallbacks(s,false,defaults);
        var forced=SoundBindings.fallbacks(s,true,defaults);
        assertEquals("none",SoundBindings.entry(s,"focus",null,automatic).getAsString());
        assertEquals("tick",SoundBindings.entry(s,"focus",null,forced).getAsString());
        assertEquals("thud",SoundBindings.entry(s,"open","weather",automatic).getAsString());
        assertEquals("tick",SoundBindings.entry(sounds("{}"),"focus",null,SoundBindings.fallbacks(sounds("{}"),false,defaults)).getAsString());
    }
}
