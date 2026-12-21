package com.gathin.tvhome.core.canvas;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import org.junit.jupiter.api.Test;

class CanvasProgramTest {
    private static CanvasProgram parse(String json) {
        return CanvasProgram.parse(JsonParser.parseString(json).getAsJsonObject());
    }

    @Test
    void imageAndOvalClipUseBoundedSourceIds() {
        CanvasProgram ok = parse("{\"draw\":[{\"op\":\"group\",\"clip\":[0,0,100,100],\"clipKind\":\"oval\",\"do\":[{\"op\":\"image\",\"src\":\"artwork:lunar-nearside\",\"x\":0,\"y\":0,\"w\":100,\"h\":100,\"fit\":\"cover\"}]}]}");
        assertEquals(java.util.List.of(), ok.errors);
        assertTrue(!parse("{\"draw\":[{\"op\":\"image\",\"src\":\"https://example.com/x.jpg\",\"x\":0,\"y\":0,\"w\":10,\"h\":10}]}").errors.isEmpty());
    }
    @Test
    void feedMetadataIsLiveAndNeverRecordedAsInvariant() {
        CanvasProgram p=parse("{\"draw\":[{\"op\":\"text\",\"text\":\"=dataMeta.gh.state\",\"x\":0,\"y\":20}]}");
        assertEquals(java.util.List.of(),p.errors);assertTrue(!p.draw.get(0).invariant);
    }

    @Test
    void nativeUsageSourceIsAllowlistedAndUnambiguous() {
        CanvasProgram ok = parse("{\"data\":{\"usage\":{\"source\":\"local_ai_usage\"}},\"draw\":[]}");
        assertEquals(java.util.List.of(), ok.errors);
        assertTrue(ok.data.containsKey("usage"));
        for (String spec : java.util.List.of("{\"source\":\"other\"}", "{\"source\":\"local_ai_usage\",\"url\":\"https://example.com\"}", "{\"source\":\"local_ai_usage\",\"value\":{}}")) {
            assertTrue(!parse("{\"data\":{\"usage\":" + spec + "},\"draw\":[]}").errors.isEmpty());
        }
    }

    @Test
    void generatedUsageMeterShowsZeroUnavailableAndStaleTruthfully() throws Exception {
        JsonObject node = JsonParser.parseString(java.nio.file.Files.readString(java.nio.file.Path.of("../../schema/fixtures/canvas/ai-usage-widget.json"))).getAsJsonObject();
        CanvasProgram p = CanvasProgram.parse(node.getAsJsonObject("props"));
        assertEquals(java.util.List.of(), p.errors);
        JsonObject data = JsonParser.parseString("{\"usage\":{\"fetchedAt\":1000,\"codex\":{\"weekly\":{\"state\":\"fresh\",\"usedPercent\":0,\"remainingPercent\":100,\"observedAt\":1000}}}}").getAsJsonObject();
        for (double now : new double[]{1000,1700}) {
            java.util.Map<String,Object> scope = new java.util.HashMap<>();
            Expr.Env env = name -> switch(name) {case "data" -> data;case "now" -> now;case "w" -> 680.0;default -> scope.get(name);};
            for (var v : p.vars.entrySet()) scope.put(v.getKey(),v.getValue().eval(env));
            java.util.List<String> texts = p.draw.stream().filter(op -> op.kind.equals("text")).map(op -> op.arg("text").string(env)).toList();
            assertTrue(texts.contains("UNAVAILABLE"), texts.toString());
            assertTrue(texts.contains("0.0% USED / 100.0% LEFT"), texts.toString());
            assertEquals(now>1600,texts.contains("STALE"),texts.toString());
        }
    }

    @Test
    void usageResetTextFollowsTheSharedClockFormatInBothModes() throws Exception {
        JsonObject node=JsonParser.parseString(java.nio.file.Files.readString(java.nio.file.Path.of("../../schema/fixtures/canvas/ai-usage-widget.json"))).getAsJsonObject();
        CanvasProgram p=CanvasProgram.parse(node.getAsJsonObject("props"));
        assertEquals(java.util.List.of(),p.errors);
        JsonObject data=JsonParser.parseString("{\"usage\":{\"fetchedAt\":1000,\"codex\":{\"weekly\":{\"state\":\"fresh\",\"usedPercent\":62,\"remainingPercent\":38,\"observedAt\":1000,\"resetsAt\":1793219400}}}}").getAsJsonObject();
        java.util.TimeZone saved=java.util.TimeZone.getDefault();java.util.Locale locale=java.util.Locale.getDefault();
        try {
            java.util.TimeZone.setDefault(java.util.TimeZone.getTimeZone("UTC"));java.util.Locale.setDefault(java.util.Locale.US);
            for (String format:java.util.List.of("12h","24h")) {
                java.util.Map<String,Object> scope=new java.util.HashMap<>();
                Expr.Env env=name->switch(name){case "data"->data;case "now"->1000.0;case "clockFormat"->format;default->scope.get(name);};
                for(var v:p.vars.entrySet())scope.put(v.getKey(),v.getValue().eval(env));
                var texts=p.draw.stream().filter(op->op.kind.equals("text")).map(op->op.arg("text").string(env)).toList();
                assertTrue(texts.contains(format.equals("12h")?"RESETS WED 8:30 PM":"RESETS WED 20:30"),texts.toString());
            }
        } finally {java.util.TimeZone.setDefault(saved);java.util.Locale.setDefault(locale);}
    }

    @Test
    void aValidGaugeParsesWithoutErrors() {
        CanvasProgram p = parse("""
            {"vars":{"pad":12},"data":{"btc":{"url":"https://example.com/p.json","every":60}},
             "draw":[
               {"op":"circle","cx":"w/2","cy":"h/2","r":"min(w,h)/2-pad","stroke":"#FFFFFF","sw":4},
               {"op":"repeat","n":12,"as":"i","do":[
                 {"op":"line","x1":"w/2+cos(i*pi/6)*40","y1":"h/2+sin(i*pi/6)*40","x2":"w/2","y2":"h/2","stroke":"=mixc('#FF0000','#00FF00',i/12)"}]},
               {"op":"text","text":"='$'+fmt(data.btc.price,0)","x":"w/2","y":"h/2","size":24,"fill":"text","align":"center"},
               {"op":"path","fill":{"linear":[0,0,0,"h"],"stops":[[0,"#FFFFFF"],[1,"#000000"]]},"do":[
                 {"op":"M","x":0,"y":0},{"op":"L","x":"w","y":"t*10"},{"op":"Z"}]}
             ]}""");
        assertEquals(java.util.List.of(), p.errors);
        assertEquals(4, p.draw.size());
        assertEquals("i", p.draw.get(1).name);
        assertEquals(60, p.data.get("btc").everySeconds);
    }

    @Test
    void reportsEachProblemWithAPath() {
        CanvasProgram p = parse("""
            {"draw":[
              {"op":"rect","x":0,"y":0,"w":"nope(1)","h":10},
              {"op":"cirle","cx":0,"cy":0,"r":1},
              {"op":"rect","x":0,"y":0,"w":"wdth","h":10,"colour":"red"},
              {"op":"text","x":0,"y":0},
              {"op":"path","do":[{"op":"rect","x":0,"y":0,"w":1,"h":1}]}
            ]}""");
        String all = String.join("\n", p.errors);
        assertTrue(all.contains("draw[0].rect.w: unknown function nope"), all);
        assertTrue(all.contains("draw[1].op: \"cirle\" is not an op"), all);
        assertTrue(all.contains("unknown name \"wdth\""), all);
        assertTrue(all.contains("draw[2].rect.colour: unknown field"), all);
        assertTrue(all.contains("draw[3].text: missing \"text\""), all);
        assertTrue(all.contains("cannot appear inside a path"), all);
    }

    @Test
    void scopesLoopVariablesAndLetBindings() {
        CanvasProgram ok = parse("""
            {"draw":[{"op":"let","name":"k","value":"w/4"},
                     {"op":"repeat","n":3,"as":"row","do":[{"op":"circle","cx":"k*row","cy":"h/2","r":4,"fill":"#FFF"}]}]}""");
        assertEquals(java.util.List.of(), ok.errors);
        CanvasProgram bad = parse("""
            {"draw":[{"op":"repeat","n":3,"as":"row","do":[]},{"op":"circle","cx":"row","cy":0,"r":1}]}""");
        assertTrue(String.join("\n", bad.errors).contains("unknown name \"row\""));
    }

    @Test
    void dataSourcesAreHttpsAndBounded() {
        CanvasProgram p = parse("""
            {"data":{"a":{"url":"http://x.example/p"},"b":{"url":"https://x.example/p","every":1},"c":{"value":{"k":1}}},"draw":[]}""");
        String all = String.join("\n", p.errors);
        assertTrue(all.contains("data.a.url"), all);
        assertTrue(all.contains("data.b.every"), all);
        assertTrue(p.data.containsKey("c"));
    }

    @Test
    void capsTheNumberOfOps() {
        StringBuilder b = new StringBuilder("{\"draw\":[");
        for (int i = 0; i < CanvasProgram.MAX_OPS + 5; i++) b.append(i == 0 ? "" : ",").append("{\"op\":\"circle\",\"cx\":0,\"cy\":0,\"r\":1}");
        CanvasProgram p = parse(b.append("]}").toString());
        assertTrue(String.join("\n", p.errors).contains("more than " + CanvasProgram.MAX_OPS));
    }

    @Test
    void onlyOpsThatDrawTheSameEveryFrameAreMarkedForRecording() {
        CanvasProgram p = parse("""
            {"vars":{"k":"w/2","spin":"t*90"},"draw":[
              {"op":"rect","x":0,"y":0,"w":"k","h":10,"fill":"=alpha('#FFFFFF',0.2)"},
              {"op":"rect","x":0,"y":0,"w":"spin","h":10},
              {"op":"text","text":"=clock('HH:mm')","x":0,"y":0},
              {"op":"let","name":"pulse","value":"=sin(t)"},
              {"op":"circle","cx":"pulse","cy":0,"r":4},
              {"op":"repeat","n":4,"as":"i","do":[
                {"op":"rect","x":"i*10","y":0,"w":4,"h":4},
                {"op":"rect","x":0,"y":0,"w":4,"h":4}]},
              {"op":"group","alpha":"=0.5+0.5*sin(t)","do":[{"op":"rect","x":0,"y":0,"w":4,"h":4}]},
              {"op":"group","rot":"=t*10","do":[{"op":"rect","x":0,"y":0,"w":4,"h":4}]}
            ]}""");
        assertEquals(java.util.List.of(), p.errors);
        java.util.List<CanvasProgram.Op> d = p.draw;
        assertTrue(d.get(0).invariant, "derived only from the size");
        assertTrue(!d.get(1).invariant, "reads a var that moves with t");
        assertTrue(!d.get(2).invariant, "clock() changes with the time");
        assertTrue(!d.get(3).invariant && !d.get(4).invariant, "let always runs; what reads it moves");
        assertTrue(d.get(5).invariant, "a fixed repeat is recorded whole");
        assertTrue(!d.get(5).body.get(0).invariant && d.get(5).body.get(1).invariant, "inside, the index varies");
        assertTrue(!d.get(6).body.get(0).invariant, "a fading group's contents are not baked");
        assertTrue(!d.get(7).invariant && d.get(7).body.get(0).invariant, "a turning group replays its fixed body");
    }
}
