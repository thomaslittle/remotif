package com.gathin.tvhome.integrations;

import android.content.Context;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.AtomicFile;
import android.system.Os;
import android.system.OsConstants;
import com.gathin.tvhome.core.integrations.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.security.KeyStore;
import java.util.*;
import javax.crypto.*;
import javax.crypto.spec.GCMParameterSpec;
import static com.gathin.tvhome.integrations.ProviderAdapter.*;

/** TV-private, single-account store. One instance per app process, used on an I/O executor.
 * No credential DTO implements Serializable or is part of a public contract. Sensitive fields
 * are transient to exclude accidental Gson serialization; persistence uses a private binary codec.
 * A durable refresh claim MUST precede sending a single-use refresh token. A claim surviving
 * restart is ambiguous and cannot be retried. Explicit native Reconnect clears it first.
 */
public final class CredentialStore {
    static final class TokenPair {
        final transient String access, refresh, client, user, login;
        final transient Set<String> scopes;
        final transient long expiresAt, refreshedAt, connectedAt;
        TokenPair(String access, String refresh, String client, String user, String login,
                  Set<String> scopes, long expiresAt, long refreshedAt, long connectedAt) {
            this.access=access; this.refresh=refresh; this.client=client; this.user=user; this.login=login;
            this.scopes=Set.copyOf(scopes); this.expiresAt=expiresAt; this.refreshedAt=refreshedAt; this.connectedAt=connectedAt;
        }
        @Override public String toString() { return "TokenPair[redacted]"; }
    }
    /** Backend must atomically/durably replace bytes or throw; read failure is never 'empty'. */
    interface Backend { byte[] read() throws Exception; void write(byte[] bytes) throws Exception; void erase() throws Exception; }
    static final class Claim {
        final transient TokenPair pair;
        final transient long generation;
        Claim(TokenPair pair,long generation){this.pair=pair;this.generation=generation;}
        @Override public String toString(){return "RefreshClaim[redacted]";}
    }
    private final Backend backend;
    private long generation;
    private TokenPair pair;
    private boolean claimed, blocked;
    CredentialStore(Backend backend) { this.backend=Objects.requireNonNull(backend); }
    public static CredentialStore android(Context context) {
        return new CredentialStore(new AndroidBackend(context.getApplicationContext()));
    }
    synchronized long generation() { load(); return generation; }
    synchronized IntegrationResult<TokenPair> current() {
        load();
        if(blocked || claimed) return IntegrationResult.fail(IntegrationError.RECONNECT_REQUIRED);
        return pair==null?IntegrationResult.fail(IntegrationError.NOT_AUTHORIZED):IntegrationResult.ok(pair);
    }
    synchronized IntegrationResult<TokenPair> read(AccountId id) {
        var read=current();
        if(!read.isOk())return read;
        return matches(id,read.value())?read:IntegrationResult.fail(IntegrationError.NOT_AUTHORIZED);
    }
    synchronized IntegrationResult<Done> replace(AccountId id,TokenPair next,long expectedGeneration) {
        load();
        if(generation!=expectedGeneration) return IntegrationResult.fail(IntegrationError.CANCELLED);
        if(blocked) return IntegrationResult.fail(IntegrationError.RECONNECT_REQUIRED);
        if(!matches(id,next)) return IntegrationResult.fail(IntegrationError.INVALID_DATA);
        return save(next,false);
    }
    synchronized IntegrationResult<Claim> beginRefresh(AccountId id) {
        var read=read(id);
        if(!read.isOk()) return IntegrationResult.fail(read.error());
        var saved=save(read.value(),true);
        return saved.isOk()?IntegrationResult.ok(new Claim(pair,generation)):IntegrationResult.fail(saved.error());
    }
    synchronized TokenPair forRevocation(AccountId id) { load(); return pair!=null&&matches(id,pair)?pair:null; }
    synchronized IntegrationResult<Done> clearAccount(AccountId id) {
        load();
        if(pair!=null&&!matches(id,pair))return IntegrationResult.fail(IntegrationError.NOT_AUTHORIZED);
        return clear();
    }
    /** Fences in-flight writes before erasing. Failure never restores local access. */
    synchronized IntegrationResult<Done> clear() {
        generation++; pair=null; claimed=false;
        try { backend.erase(); blocked=false; return IntegrationResult.ok(Done.DONE); }
        catch(Exception ignored) { blocked=true; return IntegrationResult.fail(IntegrationError.RECONNECT_REQUIRED); }
    }
    private static boolean matches(AccountId id,TokenPair p) {
        return id!=null && p!=null && "twitch".equals(id.provider()) && id.accountId().equals(p.user);
    }
    private IntegrationResult<Done> save(TokenPair next,boolean nextClaimed) {
        try {
            ByteArrayOutputStream bytes=new ByteArrayOutputStream();
            try(DataOutputStream out=new DataOutputStream(bytes)) {
                out.writeInt(1); out.writeLong(generation+1); out.writeBoolean(nextClaimed);
                out.writeUTF(next.access); out.writeUTF(next.refresh); out.writeUTF(next.client);
                out.writeUTF(next.user); out.writeUTF(next.login);
                out.writeInt(next.scopes.size()); for(String scope:next.scopes)out.writeUTF(scope);
                out.writeLong(next.expiresAt); out.writeLong(next.refreshedAt); out.writeLong(next.connectedAt);
            }
            byte[] encoded=bytes.toByteArray();
            try { backend.write(encoded); } finally { Arrays.fill(encoded,(byte)0); }
            generation++; pair=next; claimed=nextClaimed;
            return IntegrationResult.ok(Done.DONE);
        } catch(Exception ignored) {
            blocked=true; pair=null; return IntegrationResult.fail(IntegrationError.RECONNECT_REQUIRED);
        }
    }
    private void load() {
        if(blocked)return;
        byte[] bytes=null;
        try {
            bytes=backend.read();
            if(bytes==null){pair=null;claimed=false;return;}
            if(bytes.length>32768)throw new IOException();
            try(DataInputStream in=new DataInputStream(new ByteArrayInputStream(bytes))) {
                if(in.readInt()!=1)throw new IOException();
                long diskGeneration=in.readLong(); if(diskGeneration<generation)throw new IOException();
                boolean diskClaimed=in.readBoolean();
                String access=in.readUTF(),refresh=in.readUTF(),client=in.readUTF(),user=in.readUTF(),login=in.readUTF();
                int count=in.readInt(); if(count<0||count>8)throw new IOException();
                Set<String> scopes=new HashSet<>();for(int i=0;i<count;i++)scopes.add(in.readUTF());
                long expires=in.readLong(),refreshed=in.readLong(),connected=in.readLong();
                if(in.available()!=0 || access.isEmpty() || refresh.isEmpty() || !user.matches("[0-9]{1,128}")
                    || expires<0 || refreshed<0 || connected<0)throw new IOException();
                pair=new TokenPair(access,refresh,client,user,login,scopes,expires,refreshed,connected);
                generation=diskGeneration; claimed=diskClaimed;
            }
        } catch(Exception ignored){blocked=true;pair=null;}
        finally{if(bytes!=null)Arrays.fill(bytes,(byte)0);}
    }
    /** Android-only backend: AES-GCM key never leaves AndroidKeyStore; ciphertext stays under
     * getNoBackupFilesDir (excluded from both cloud backup and device transfer). Manifest also
     * has allowBackup=false. Missing/invalid keys do not silently regenerate over existing data.
     * AtomicFile supplies recovery; explicit file/directory fsync and readback guard durability.
     * Hardware backing is accepted when supplied by the platform, never assumed or required.
     */
    private static final class AndroidBackend implements Backend {
        private static final String ALIAS="remotif.twitch.credentials.v1";
        private final File directory;
        private final AtomicFile file;
        private final byte[] aad;
        AndroidBackend(Context context){
            directory=new File(context.getNoBackupFilesDir(),"integrations");
            file=new AtomicFile(new File(directory,"twitch.credentials"));
            aad=(context.getPackageName()+":twitch:1").getBytes(StandardCharsets.UTF_8);
        }
        private SecretKey key(boolean create) throws Exception {
            KeyStore ks=KeyStore.getInstance("AndroidKeyStore");ks.load(null);
            if(ks.containsAlias(ALIAS))return (SecretKey)ks.getKey(ALIAS,null);
            if(!create)throw new IOException("credential_key_unavailable");
            KeyGenerator generator=KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES,"AndroidKeyStore");
            generator.init(new KeyGenParameterSpec.Builder(ALIAS,KeyProperties.PURPOSE_ENCRYPT|KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256).build());
            return generator.generateKey();
        }
        public byte[] read() throws Exception {
            byte[] encoded;
            try(InputStream in=file.openRead()){encoded=bounded(in);}
            catch(FileNotFoundException missing){
                if(file.getBaseFile().exists() || new File(file.getBaseFile()+".bak").exists())throw missing;
                return null;
            }
            try {
                if(encoded.length<29 || encoded[0]!=1)throw new IOException();
                Cipher cipher=Cipher.getInstance("AES/GCM/NoPadding");
                cipher.init(Cipher.DECRYPT_MODE,key(false),new GCMParameterSpec(128,Arrays.copyOfRange(encoded,1,13)));
                cipher.updateAAD(aad);return cipher.doFinal(encoded,13,encoded.length-13);
            } finally{Arrays.fill(encoded,(byte)0);}
        }
        public void write(byte[] plain) throws Exception {
            if(!directory.isDirectory()&&!directory.mkdirs())throw new IOException();
            // Recover any interrupted prior AtomicFile write before deciding whether key creation is safe.
            boolean existed=file.getBaseFile().exists() || new File(file.getBaseFile()+".bak").exists();
            Cipher cipher=Cipher.getInstance("AES/GCM/NoPadding");cipher.init(Cipher.ENCRYPT_MODE,key(!existed));cipher.updateAAD(aad);
            byte[] encrypted=cipher.doFinal(plain);
            ByteArrayOutputStream bytes=new ByteArrayOutputStream();bytes.write(1);bytes.write(cipher.getIV());bytes.write(encrypted);
            byte[] encoded=bytes.toByteArray();FileOutputStream stream=null;
            try {
                stream=file.startWrite();stream.write(encoded);stream.getFD().sync();file.finishWrite(stream);stream=null;
                syncDirectory();
                try(InputStream in=file.openRead()){if(!Arrays.equals(encoded,bounded(in)))throw new IOException();}
            } catch(Exception failure){if(stream!=null)file.failWrite(stream);throw failure;}
            finally{Arrays.fill(encrypted,(byte)0);Arrays.fill(encoded,(byte)0);}
        }
        public void erase() throws Exception {
            // Destroying the key also makes a failed ciphertext deletion unusable after restart.
            KeyStore ks=KeyStore.getInstance("AndroidKeyStore");ks.load(null);ks.deleteEntry(ALIAS);
            file.delete();
            if(directory.exists())syncDirectory();
            if(file.getBaseFile().exists() || new File(file.getBaseFile()+".bak").exists() || new File(file.getBaseFile()+".new").exists())throw new IOException();
        }
        private void syncDirectory() throws Exception {
            var fd=Os.open(directory.getAbsolutePath(),OsConstants.O_RDONLY,0);
            try{Os.fsync(fd);}finally{Os.close(fd);}
        }
        private static byte[] bounded(InputStream in) throws IOException {
            ByteArrayOutputStream bytes=new ByteArrayOutputStream();byte[] buffer=new byte[2048];int read;
            while((read=in.read(buffer))!=-1){if(bytes.size()+read>32768)throw new IOException();bytes.write(buffer,0,read);}
            return bytes.toByteArray();
        }
    }
}
