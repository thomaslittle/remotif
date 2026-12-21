package com.gathin.tvhome.integrations;

import com.gathin.tvhome.core.integrations.*;
import com.google.gson.*;
import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.*;
import java.util.function.*;
import javax.net.ssl.HttpsURLConnection;
import static com.gathin.tvhome.integrations.ProviderAdapter.*;

/** Device codes live only in this TV-private state machine. No browser is opened here.
 * The native host owns consent and may display only ConnectProgress. Both TV and phone UI
 * can use that same sanitized progress; desktop lifetime has no effect on this attempt.
 * https://dev.twitch.tv/docs/authentication/getting-tokens-oauth/#device-code-grant-flow
 * https://www.rfc-editor.org/rfc/rfc8628#section-3.5
 */
public final class TwitchDeviceFlow {
    public enum ProgressStatus { PENDING, READY, DENIED, EXPIRED, CANCELLED, UNAVAILABLE }
    public record ConnectProgress(String attemptId,String verificationUrl,String userCode,long expiresAt,ProgressStatus status) {}
    enum Endpoint {
        DEVICE("https://id.twitch.tv/oauth2/device",false), TOKEN("https://id.twitch.tv/oauth2/token",false),
        VALIDATE("https://id.twitch.tv/oauth2/validate",true), FOLLOWERS("https://api.twitch.tv/helix/channels/followers",true),
        REVOKE("https://id.twitch.tv/oauth2/revoke",false);
        final String url;final boolean get;
        Endpoint(String url,boolean get){this.url=url;this.get=get;}
    }
    static final class Request {
        final transient Endpoint endpoint;
        final transient Map<String,String> parameters,headers;
        Request(Endpoint endpoint,Map<String,String> parameters,Map<String,String> headers){
            this.endpoint=endpoint;this.parameters=Map.copyOf(parameters);this.headers=Map.copyOf(headers);
        }
        @Override public String toString(){return "TwitchRequest["+endpoint+"]";}
    }
    static final class Reply {
        final transient int status;final transient String body;
        Reply(int status,String body){this.status=status;this.body=body;}
        @Override public String toString(){return "TwitchReply["+status+"]";}
    }
    interface Http { CompletionStage<Reply> send(Request request); }
    static final class Tokens {
        final transient String access,refresh;final transient Set<String> scopes;final transient long expiresIn;
        Tokens(String a,String r,Set<String>s,long e){access=a;refresh=r;scopes=s;expiresIn=e;}
        @Override public String toString(){return "TwitchTokens[redacted]";}
    }
    private final Object gate;
    private final String client;
    private final Http http;
    private final IntegrationRuntime.Clock clock;
    private final IntegrationRuntime.Scheduler scheduler;
    private final Consumer<ConnectProgress> progress;
    private Attempt attempt;
    private static final class Attempt {
        final ConnectRequest request;
        final CompletableFuture<IntegrationResult<AccountConnection>> result=new CompletableFuture<>();
        final long startMono,startWall;
        long deadlineMono,expiresWall,interval=5000;
        transient String device,user,url;
        IntegrationRuntime.Cancellable timer,expiry;
        boolean finished,shown;
        final Function<Tokens,CompletionStage<IntegrationResult<AccountConnection>>> accept;
        Attempt(ConnectRequest r,IntegrationRuntime.Clock c,Function<Tokens,CompletionStage<IntegrationResult<AccountConnection>>> accept){
            request=r;startMono=c.monotonicMillis();startWall=c.wallMillis();expiresWall=r.expiresAt();deadlineMono=startMono+(r.expiresAt()-startWall);this.accept=accept;
        }
    }
    TwitchDeviceFlow(Object gate,String client,Http http,IntegrationRuntime.Clock clock,
            IntegrationRuntime.Scheduler scheduler,Consumer<ConnectProgress> progress){
        this.gate=gate;this.client=client;this.http=http;this.clock=clock;this.scheduler=scheduler;this.progress=progress;
    }
    CompletionStage<IntegrationResult<AccountConnection>> start(ConnectRequest r,
            Function<Tokens,CompletionStage<IntegrationResult<AccountConnection>>> accept){
        Attempt a;
        synchronized(gate){
            if(attempt!=null&&!attempt.finished)return CompletableFuture.completedFuture(IntegrationResult.fail(IntegrationError.UNAVAILABLE));
            a=new Attempt(r,clock,accept);attempt=a;
            a.expiry=scheduler.schedule(Math.max(0,r.expiresAt()-clock.wallMillis()),()->finish(a,IntegrationResult.fail(IntegrationError.EXPIRED)));
        }
        call(http,new Request(Endpoint.DEVICE,Map.of("client_id",client,"scopes",""),Map.of())).whenComplete((reply,error)->{
            if(!active(a))return;
            if(error!=null || reply==null || reply.status!=200){finish(a,IntegrationResult.fail(IntegrationError.UNAVAILABLE));return;}
            try {
                JsonObject json=json(reply);
                String device=text(json,"device_code",2048),user=text(json,"user_code",32);
                if(!user.matches("[A-Za-z0-9-]{4,32}"))throw new IllegalArgumentException();
                String url=verificationUrl(text(json,"verification_uri",2048),user);
                long lifetime=seconds(json,"expires_in",86400)*1000;
                long interval=json.has("interval")?seconds(json,"interval",3600)*1000:5000;
                synchronized(gate){
                    if(!isActive(a))return;
                    a.device=device;a.user=user;a.url=url;a.interval=interval;
                    a.expiresWall=Math.min(a.expiresWall,a.startWall+lifetime);
                    a.deadlineMono=Math.min(a.deadlineMono,a.startMono+lifetime);
                    a.expiry.cancel();a.expiry=scheduler.schedule(Math.max(0,a.deadlineMono-clock.monotonicMillis()),()->finish(a,IntegrationResult.fail(IntegrationError.EXPIRED)));
                    a.shown=true;
                    publish(new ConnectProgress(r.attemptId(),url,user,a.expiresWall,ProgressStatus.PENDING));
                }
                pollLater(a);
            }catch(RuntimeException invalid){finish(a,IntegrationResult.fail(IntegrationError.INVALID_DATA));}
        });
        return a.result;
    }
    boolean current(ConnectRequest request){synchronized(gate){return attempt!=null&&attempt.request==request&&isActive(attempt);}}
    private boolean isActive(Attempt a){return attempt==a&&!a.finished&&clock.wallMillis()>=a.startWall
        &&clock.wallMillis()<a.expiresWall&&clock.monotonicMillis()>=a.startMono&&clock.monotonicMillis()<a.deadlineMono
        &&Math.abs((clock.wallMillis()-a.startWall)-(clock.monotonicMillis()-a.startMono))<=1000;}
    private boolean active(Attempt a){
        synchronized(gate){if(attempt!=a||a.finished)return false;if(isActive(a))return true;}
        finish(a,IntegrationResult.fail(IntegrationError.EXPIRED));return false;
    }
    void cancel(String id){Attempt a;synchronized(gate){a=attempt;if(a==null||!a.request.attemptId().equals(id))return;}finish(a,IntegrationResult.fail(IntegrationError.CANCELLED));}
    void cancelAll(){Attempt a;synchronized(gate){a=attempt;}if(a!=null)finish(a,IntegrationResult.fail(IntegrationError.CANCELLED));}
    private void pollLater(Attempt a){synchronized(gate){if(isActive(a))a.timer=scheduler.schedule(a.interval,()->poll(a));}}
    private void poll(Attempt a){
        if(!active(a))return;
        Request request;
        synchronized(gate){if(!isActive(a))return;request=new Request(Endpoint.TOKEN,Map.of("client_id",client,"scopes","","device_code",a.device,"grant_type","urn:ietf:params:oauth:grant-type:device_code"),Map.of());}
        call(http,request).whenComplete((reply,error)->{
            if(!active(a))return;
            if(error!=null){synchronized(gate){a.interval=Math.min(3_600_000,Math.max(5000,a.interval*2));}pollLater(a);return;}
            try {
                if(reply.status==200){
                    Tokens tokens=tokens(reply);
                    // Private code is no longer needed while token validation is outstanding.
                    synchronized(gate){a.device=null;}
                    a.accept.apply(tokens).whenComplete((result,failed)->{
                        if(!active(a))return;
                        finish(a,failed==null&&result!=null?result:IntegrationResult.fail(IntegrationError.UNAVAILABLE));
                    });return;
                }
                JsonObject json=json(reply);
                String status=json.has("error")?text(json,"error",128):text(json,"message",128);
                switch(status){
                    case "authorization_pending" -> pollLater(a);
                    case "slow_down" -> {synchronized(gate){a.interval=Math.addExact(a.interval,5000);}pollLater(a);}
                    case "access_denied" -> finish(a,IntegrationResult.fail(IntegrationError.NOT_AUTHORIZED));
                    case "expired_token","invalid device code" -> finish(a,IntegrationResult.fail(IntegrationError.EXPIRED));
                    default -> finish(a,IntegrationResult.fail(IntegrationError.UNAVAILABLE));
                }
            }catch(RuntimeException invalid){finish(a,IntegrationResult.fail(IntegrationError.INVALID_DATA));}
        });
    }
    void complete(ConnectRequest request,IntegrationResult<AccountConnection> result){
        synchronized(gate){if(attempt!=null&&attempt.request==request)finish(attempt,result);}
    }
    private void finish(Attempt a,IntegrationResult<AccountConnection> result){
        ConnectProgress terminal=null;
        synchronized(gate){
            if(attempt!=a||a.finished)return;
            a.finished=true;a.device=null;a.user=null;a.url=null;
            if(a.timer!=null)a.timer.cancel();if(a.expiry!=null)a.expiry.cancel();
            if(a.shown){
                ProgressStatus state=result.isOk()?ProgressStatus.READY:switch(result.error()){
                    case CANCELLED -> ProgressStatus.CANCELLED;case EXPIRED -> ProgressStatus.EXPIRED;
                    case NOT_AUTHORIZED -> ProgressStatus.DENIED;default -> ProgressStatus.UNAVAILABLE;};
                terminal=new ConnectProgress(a.request.attemptId(),null,null,a.expiresWall,state);
            }
        }
        a.result.complete(result);
        if(terminal!=null)publish(terminal);
    }
    private void publish(ConnectProgress value){try{progress.accept(value);}catch(RuntimeException ignored){/* never log provider state */}}
    static CompletionStage<Reply> call(Http http,Request request){
        try{return Objects.requireNonNull(http.send(request));}
        catch(RuntimeException failure){
            CompletableFuture<Reply> failed=new CompletableFuture<>();
            failed.completeExceptionally(new IOException("twitch_unavailable"));return failed;
        }
    }
    static JsonObject json(Reply reply){
        if(reply.body==null || reply.body.getBytes(StandardCharsets.UTF_8).length>32768)throw new IllegalArgumentException();
        return JsonParser.parseString(reply.body).getAsJsonObject();
    }
    static String text(JsonObject json,String field,int max){
        JsonElement v=json.get(field);
        if(v==null||!v.isJsonPrimitive()||!v.getAsJsonPrimitive().isString())throw new IllegalArgumentException();
        String value=v.getAsString();if(value.isEmpty()||value.length()>max||value.chars().anyMatch(c->c<32||c==127))throw new IllegalArgumentException();return value;
    }
    static long integer(JsonObject json,String field,long max){
        JsonElement v=json.get(field);if(v==null||!v.isJsonPrimitive()||!v.getAsJsonPrimitive().isNumber())throw new IllegalArgumentException();
        long value=v.getAsBigDecimal().longValueExact();if(value<0||value>max)throw new IllegalArgumentException();return value;
    }
    static long seconds(JsonObject json,String field,long max){long value=integer(json,field,max);if(value==0)throw new IllegalArgumentException();return value;}
    static Set<String> scopes(JsonObject json,String field){
        JsonArray array=json.getAsJsonArray(field);if(array==null||array.size()>8)throw new IllegalArgumentException();
        Set<String> scopes=new HashSet<>();for(JsonElement item:array){if(!item.isJsonPrimitive()||!item.getAsJsonPrimitive().isString())throw new IllegalArgumentException();scopes.add(item.getAsString());}return Set.copyOf(scopes);
    }
    static Tokens tokens(Reply reply){
        JsonObject json=json(reply);if(!"bearer".equalsIgnoreCase(text(json,"token_type",20)))throw new IllegalArgumentException();
        Set<String> scopes=scopes(json,"scope");if(!scopes.isEmpty())throw new IllegalArgumentException();
        return new Tokens(text(json,"access_token",4096),text(json,"refresh_token",4096),scopes,seconds(json,"expires_in",31_536_000));
    }
    private static String verificationUrl(String value,String user){
        URI uri=URI.create(value);
        if(!"https".equals(uri.getScheme())||!"www.twitch.tv".equals(uri.getHost())||!"/activate".equals(uri.getRawPath())
            ||uri.getPort()!=-1||uri.getUserInfo()!=null||uri.getFragment()!=null)throw new IllegalArgumentException();
        if(uri.getRawQuery()!=null){
            Map<String,String> query=new HashMap<>();
            for(String pair:uri.getRawQuery().split("&",-1)){
                String[] parts=pair.split("=",-1);if(parts.length!=2||query.put(parts[0],parts[1])!=null)throw new IllegalArgumentException();
            }
            if(!query.keySet().equals(Set.of("public","device-code"))||!"true".equals(query.get("public"))||!user.equals(query.get("device-code")))throw new IllegalArgumentException();
        }
        return "https://www.twitch.tv/activate?public=true&device-code="+user;
    }
    /** No arbitrary URL transport: endpoint enum, TLS, bounded bodies, no redirects/cookies/logs.
     * Construction does no I/O. The host must supply a dedicated bounded I/O executor.
     */
    static Http https(Executor executor){return request->CompletableFuture.supplyAsync(()->{
        HttpsURLConnection connection=null;
        try {
            String form=form(request.parameters);
            URL url=new URL(request.endpoint.url+(request.endpoint.get&&!form.isEmpty()?"?"+form:""));
            connection=(HttpsURLConnection)url.openConnection(Proxy.NO_PROXY);
            connection.setInstanceFollowRedirects(false);connection.setConnectTimeout(10_000);connection.setReadTimeout(10_000);connection.setUseCaches(false);
            connection.setRequestMethod(request.endpoint.get?"GET":"POST");
            connection.setRequestProperty("Accept","application/json");
            for(var header:request.headers.entrySet())connection.setRequestProperty(header.getKey(),header.getValue());
            if(!request.endpoint.get){
                byte[] bytes=form.getBytes(StandardCharsets.UTF_8);connection.setDoOutput(true);
                connection.setRequestProperty("Content-Type","application/x-www-form-urlencoded");connection.setFixedLengthStreamingMode(bytes.length);
                try(OutputStream out=connection.getOutputStream()){out.write(bytes);}finally{Arrays.fill(bytes,(byte)0);}
            }
            int status=connection.getResponseCode();
            if(status>=300&&status<400)throw new IOException();
            InputStream source=status>=400?connection.getErrorStream():connection.getInputStream();
            ByteArrayOutputStream body=new ByteArrayOutputStream();
            if(source!=null)try(InputStream in=source){byte[] buffer=new byte[2048];int n;while((n=in.read(buffer))!=-1){if(body.size()+n>32768)throw new IOException();body.write(buffer,0,n);}}
            return new Reply(status,body.toString(StandardCharsets.UTF_8.name()));
        }catch(Exception ignored){throw new CompletionException(new IOException("twitch_unavailable"));}
        finally{if(connection!=null)connection.disconnect();}
    },executor);}
    private static String form(Map<String,String> parameters) throws UnsupportedEncodingException {
        StringJoiner result=new StringJoiner("&");for(var pair:parameters.entrySet())result.add(URLEncoder.encode(pair.getKey(),"UTF-8")+"="+URLEncoder.encode(pair.getValue(),"UTF-8"));return result.toString();
    }
}
