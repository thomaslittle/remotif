import { useEffect, useMemo, useRef, useState } from 'react';
import { BrandMark } from '../components/BrandMark';
import { Icon } from '../components/Icon';
import { Segmented } from '../components/Segmented';
import { Spinner } from '../components/AsyncState';
import { Button } from '../components/ui/button';
import { Field, FieldLabel } from '../components/ui/field';
import { Input } from '../components/ui/input';
import { useTv } from '../lib/store';
import { messageOf, parsePairInput } from '../lib/transport';

type Mode = 'companion' | 'bridge';

/** True when this page was opened over the LAN rather than from localhost. */
function servedByLan(): boolean {
  if (typeof window === 'undefined') return false;
  const host = window.location.hostname;
  return window.location.protocol === 'http:' && host !== 'localhost' && host !== '127.0.0.1';
}

function defaultCompanionAddress(saved?: string | null): string {
  if (saved) return saved;
  if (typeof window === 'undefined') return '';
  return window.location.origin;
}

function phoneLabel(): string {
  const ua = typeof navigator === 'undefined' ? '' : navigator.userAgent;
  if (/iPhone|iPad/i.test(ua)) return 'iPhone';
  if (/Android/i.test(ua)) return 'Android phone';
  return 'Browser';
}

export function ConnectScreen({ onConnected }: { onConnected: () => void }) {
  const { connect, connecting, error, connection, client, toast } = useTv();
  const hashPair = typeof window !== 'undefined' && window.location.hash.includes('pair');
  // TV direct is the default. A page opened from a desktop bridge arrives with its
  // pair link (#token=...), and a saved bridge session keeps its own mode.
  const bridgeServed =
    typeof window !== 'undefined' && window.location.hash.includes('token=');
  const [mode, setMode] = useState<Mode>(
    hashPair ? 'companion' : bridgeServed || connection?.mode === 'bridge' ? 'bridge' : 'companion',
  );
  const [address, setAddress] = useState(
    connection?.mode === 'companion' ? connection.baseUrl : defaultCompanionAddress(),
  );
  const [token, setToken] = useState(connection?.mode === 'bridge' ? connection.token : '');
  const [code, setCode] = useState('');
  const [showToken, setShowToken] = useState(false);
  const [showHelp, setShowHelp] = useState(false);
  const [pairError, setPairError] = useState<string | null>(null);
  const autoTried = useRef(false);
  const tvServed = useMemo(servedByLan, []);

  // Opening a pair link (or scanning its QR) fills the fields and connects.
  useEffect(() => {
    if (autoTried.current) return;
    autoTried.current = true;
    const raw = window.location.hash;
    const at = raw.indexOf('token=');
    if (at < 0) return;
    const value = decodeURIComponent(raw.slice(at + 6).split('&')[0]);
    if (!value) return;
    const baseUrl = window.location.origin;
    setMode('bridge');
    setAddress(baseUrl);
    setToken(value);
    void (async () => {
      const ok = await connect({ baseUrl, token: value, savedAt: Date.now(), mode: 'bridge' });
      if (ok) onConnected();
    })();
  }, [connect, onConnected]);

  const submit = async (event: React.FormEvent) => {
    event.preventDefault();
    if (mode === 'companion') {
      const clean = code.replace(/[^A-Za-z0-9]/g, '');
      if (clean.length !== 6) {
        setPairError('Enter the six-character code shown on the TV.');
        return;
      }
      setPairError(null);
      try {
        const paired = await client.pairWithCode(address, clean, phoneLabel());
        const ok = await connect(paired);
        if (ok) onConnected();
      } catch (problem) {
        setPairError(messageOf(problem));
        toast(messageOf(problem), 'error');
      }
      return;
    }
    let pair: { baseUrl: string; token: string };
    try {
      pair = parsePairInput(address, token);
    } catch (problem) {
      toast(messageOf(problem), 'error');
      return;
    }
    const ok = await connect({ ...pair, savedAt: Date.now(), mode: 'bridge' });
    if (ok) onConnected();
  };

  const paste = async () => {
    const text = await client.readClipboard();
    if (!text) {
      toast('Clipboard access is unavailable. Paste the link into the address field.', 'error');
      return;
    }
    try {
      const pair = parsePairInput(text);
      setMode('bridge');
      setAddress(pair.baseUrl);
      setToken(pair.token);
      toast('Pair link filled in', 'success');
    } catch {
      setAddress(text);
    }
  };

  return (
    <main className="connect">
      <section className="connect-intro">
        <BrandMark size={30} />
        <h1>Pair this phone with your TV.</h1>
        <p className="lede">
          Change how your TV’s Home looks from the sofa: preview a design, apply it, and undo it
          exactly. Everything stays on your home network. There is no account.
        </p>
        <div className="connect-paths" aria-label="Two ways to connect">
          <div className={mode === 'companion' ? 'is-current' : ''}>
            <strong>
              <Icon name="tv" size={17} />
              TV direct
            </strong>
            <p>
              The phone talks to Remotif Home on the TV. No computer needed. Designs with preview,
              apply and Undo, D-pad and opening apps.
            </p>
          </div>
          <div className={mode === 'bridge' ? 'is-current' : ''}>
            <strong>
              <Icon name="system" size={17} />
              Desktop bridge
            </strong>
            <p>
              Remotif on your computer holds the TV connection. Adds live preview, the full remote,
              clean up, Home layout, routines and Motif.
            </p>
          </div>
        </div>
        <p className="connect-runtime">
          A browser cannot reach the TV on its own. Open this page from the address the TV shows, or
          from the pair link in Remotif on your computer.
        </p>
      </section>

      <section className="connect-panel" aria-label="Connect">
      <div className="connect-mode">
        <Segmented
          value={mode}
          onChange={(next) => setMode(next as Mode)}
          ariaLabel="Connection type"
          options={[
            { value: 'companion', label: 'TV direct' },
            { value: 'bridge', label: 'Desktop bridge' },
          ]}
        />
      </div>

      <form className="connect-form" onSubmit={submit}>
        <Field>
          <FieldLabel htmlFor="connect-address">
            {mode === 'companion' ? 'TV address' : 'Bridge address'}
          </FieldLabel>
          <span className="input-wrap">
            <Icon name="link" size={18} />
            <Input
              id="connect-address"
              className="border-0 bg-transparent px-0 focus-visible:ring-0"
              value={address}
              onChange={(event) => setAddress(event.target.value)}
              placeholder={mode === 'companion' ? 'http://192.168.1.40:8787' : 'http://192.168.1.20:8787'}
              autoCapitalize="none"
              autoCorrect="off"
              spellCheck={false}
              inputMode="url"
              autoComplete="url"
              aria-label={mode === 'companion' ? 'TV address' : 'Bridge address'}
            />
          </span>
        </Field>

        {mode === 'companion' ? (
          <Field>
            <FieldLabel htmlFor="connect-code">Pairing code on the TV</FieldLabel>
            <span className="input-wrap">
              <Icon name="shield" size={18} />
              <Input
                id="connect-code"
                className="border-0 bg-transparent px-0 focus-visible:ring-0"
                value={code}
                onChange={(event) => setCode(event.target.value.toUpperCase())}
                placeholder="ABC 123"
                autoCapitalize="characters"
                autoCorrect="off"
                spellCheck={false}
                maxLength={8}
                autoComplete="one-time-code"
                aria-label="Pairing code on the TV"
              />
            </span>
          </Field>
        ) : (
          <Field>
            <FieldLabel htmlFor="connect-token">Pairing token</FieldLabel>
            <span className="input-wrap">
              <Icon name="shield" size={18} />
              <Input
                id="connect-token"
                className="border-0 bg-transparent px-0 focus-visible:ring-0"
                value={token}
                onChange={(event) => setToken(event.target.value)}
                type={showToken ? 'text' : 'password'}
                placeholder="ABCD-EFGH-IJKL-MNOP"
                autoCapitalize="characters"
                autoCorrect="off"
                spellCheck={false}
                autoComplete="off"
                aria-label="Pairing token"
              />
              <Button
                type="button"
                variant="link"
                size="none"
                className="input-action"
                onClick={() => setShowToken((value) => !value)}
                aria-label={showToken ? 'Hide token' : 'Show token'}
              >
                {showToken ? 'Hide' : 'Show'}
              </Button>
            </span>
          </Field>
        )}

        {tvServed && mode === 'companion' && (
          <p className="connect-served">
            This page was served from {window.location.origin}. If the TV served it, the address above is already right.
          </p>
        )}

        {error && (
          <div className="connect-error" role="alert">
            <Icon name="alert" size={18} />
            <span>{error}</span>
          </div>
        )}
        {pairError && (
          <div className="connect-error" role="alert">
            <Icon name="alert" size={18} />
            <span>{pairError}</span>
          </div>
        )}

        <Button type="submit" variant="primary" size="lg" disabled={connecting}>
          {connecting ? (
            <>
              <Spinner size={18} />
              {mode === 'companion' ? 'Pairing with the TV…' : 'Looking for Remotif…'}
            </>
          ) : (
            <>
              {mode === 'companion' ? 'Pair with TV' : 'Connect'}
              <Icon name="chevron" size={18} />
            </>
          )}
        </Button>

        {mode === 'bridge' && (
          <Button type="button" variant="secondary" className="w-full" onClick={() => void paste()}>
            <Icon name="copy" size={17} />
            Paste a pair link
          </Button>
        )}
      </form>

      <Button
        type="button"
        variant="link"
        size="none"
        className="connect-help-toggle"
        aria-expanded={showHelp}
        onClick={() => setShowHelp((value) => !value)}
      >
        <Icon name="qr" size={17} />
        {mode === 'companion' ? 'Where is the code?' : 'Where do I find this?'}
        <Icon name="chevron" size={15} className={showHelp ? 'rot-up' : 'rot-down'} />
      </Button>

      {showHelp && (
        <div className="connect-help">
          {mode === 'companion' ? (
            <>
              <p>
                On the TV, open <strong>Phone</strong> in the Remotif Home top bar and turn the
                companion on. The TV shows an address and a six-character code.
              </p>
              <p>
                Open that address in this browser, choose <strong>TV direct</strong>, and type the
                code once. The TV issues this phone its own scoped token; nothing goes through a
                computer.
              </p>
              <p>
                The TV's applied design and Undo live on the TV, so they survive this phone
                disconnecting or being revoked.
              </p>
            </>
          ) : (
            <>
              <p>
                Keep your TV and computer on the same network. Open Remotif on the computer, choose your TV
                when it appears, and follow the guided setup. Approve the TV’s prompt if it asks.
              </p>
              <details>
                <summary>TV not showing up?</summary>
                <p>
                  Check the TV’s debugging settings and use <strong>Look for my TV</strong> in Remotif.
                  If discovery still cannot find it, use <strong>Enter TV address</strong>. If the TV offers
                  a wireless pairing code, use <strong>My TV shows a pairing code</strong> and follow its guidance.
                </p>
              </details>
              <p>
                On the computer running Remotif, open <strong>Settings → Phone bridge</strong> and press{' '}
                <strong>Start phone bridge</strong>. It shows a pair link and token for the TV that is
                already selected. Both devices must be on the same network.
              </p>
              <pre>
                <code>http://192.168.1.20:8787/#token=ABCD-EFGH-IJKL-MNOP</code>
              </pre>
              <p>
                The bridge runs only while it is started, answers on your local network only, and
                requires that token for every request. The desktop bridge is the only path to
                cleanup, routines, Motif, capture and APK installs.
              </p>
            </>
          )}
        </div>
      )}

      </section>

      <footer className="connect-foot">
        <span className="dot" aria-hidden="true" />
        No account and no cloud relay. The TV connection stays on your network.
      </footer>
    </main>
  );
}
