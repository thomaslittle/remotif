import day from './assets/tv/window-seat-1920.webp';


const repo = 'https://github.com/thomaslittle/remotif';
const release = repo + '/releases/download/v0.1.0-preview.20261220.1/Remotif-0.1.0-preview.20261220.1-windows-x64.zip';
export function App() {
  return <>
    <a className="skip" href="#main">Skip to content</a>
    <header>
      <img src={import.meta.env.BASE_URL + 'remotif.svg'} alt="Remotif" width="142" height="42" />
      <nav><a href="#setup">Connect your TV</a><a href={repo}>GitHub ↗</a></nav>
    </header>
    <main id="main">
      <section className="intro">
        <div>
          <h1>Put your favorite apps first.</h1>
          <p>Arrange your Android TV or Google TV Home screen from your Windows PC.</p>
        </div>
        <div className="download">
          <a href={release}>Download for Windows <span aria-hidden="true">↓</span></a>
          <small>Windows x64 · Unsigned preview · <a href={release+'.sha256'}>SHA-256</a></small>
        </div>
      </section>
      <figure>
        <figcaption><strong>Window Seat</strong><span>Captured on a Sony BRAVIA</span></figcaption>
        <img className="tv" src={day} width="1920" height="1080" alt="Window Seat with Spotify selected beside Netflix, Twitch and Plex." />
      </figure>
      <section className="guide" id="setup">
        <h2>Connect your TV</h2>
        <ol>
          <li><h3>Open Remotif on your PC</h3><p>Extract the entire ZIP and open <strong>Remotif.exe</strong>. Windows may show an unknown publisher warning. You can check the download against the <a href={release+'.sha256'}>published checksum</a>.</p></li>
          <li><h3>Pick up your TV remote</h3><p>On Google TV, go to Settings → System → About. Press Android TV OS build seven times. Under Developer options, turn on Wireless debugging if available.</p></li>
          <li><h3>Choose your TV in Remotif</h3><p>Keep both devices on the same home network. If the TV shows a pairing code, choose <strong>My TV shows a pairing code</strong> in Remotif. Approve your computer on the TV, then save your first backup. <a href="#help">TV missing?</a></p></li>
          <li><h3>Try a layout</h3><p>Open Designs and choose Window Seat. Move the app you use most to the front. Preview your layout before you apply it.</p><p>Changing Home requires the included development-signed launcher. Keep the original launcher installed. You can use the remote without changing Home.</p></li>
        </ol>
      </section>
      <section className="guide" id="help">
        <h2>Before you change anything</h2>
        <div>
          <details open><summary>What if my TV doesn’t appear?</summary><p>Wake the TV and choose Look for my TV. If your TV shows a code, choose <strong>My TV shows a pairing code</strong> in Remotif. Enter the pairing address and code from the TV, then choose <strong>Pair</strong>. Connect using the address on the main Wireless debugging screen. USB debugging alone may not enable a network connection. <a href={repo+'/blob/main/docs/setup-sources.md#advanced-connection-troubleshooting'}>Check the connection settings</a>.</p></details>
          <details><summary>Can I undo a change?</summary><p>Undo restores the previous design and screensaver. To turn an app back on, open its backup. Keep the Remotif folder in %APPDATA% when you update.</p></details>
          <details><summary>Which TVs work?</summary><p>Remotif has been tested on a Sony BRAVIA. The launcher needs Android TV or Google TV. It won’t run on Samsung Tizen, LG webOS or Roku.</p><p>In TVs, search 552 reports from <a href="https://cleanyour.tv/">Gathin’s CleanYourTV community</a> by model or firmware. The reports describe other people’s setups. They never choose apps to disable on yours. <a href="https://github.com/Gathin23/cleanyourtv/blob/main/CONTRIBUTING.md">Share your experience</a>.</p></details>
          <details><summary>Do I need an account?</summary><p>Local controls work without signing in. Browsing or sharing community designs requires an account. Optional AI features send your request and context to your chosen provider.</p></details>
        </div>
      </section>
    </main>
    <footer><img src={import.meta.env.BASE_URL+'remotif.svg'} width="115" alt="Remotif"/><a href={repo+'/releases/latest'}>Release notes ↗</a></footer>
  </>;
}
