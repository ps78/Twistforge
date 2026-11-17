// The app shell: a slim header and three pages, chosen by the URL hash so a link (and the PWA's
// offline shell) always lands on the right one without a router.

import { useEffect, useState } from "react";
import { PlayPage, type Incoming } from "./play/PlayPage";
import { ScanPage } from "./scan/ScanPage";
import { StatusPage } from "./StatusPage";

/** The app's pages. */
type Page = "play" | "scan" | "status";

/** The page a URL hash names; anything but `#/scan` and `#/status` is the Play page. */
const pageOf = (hash: string): Page => (hash === "#/status" ? "status" : hash === "#/scan" ? "scan" : "play");

/** The whole app: the header with its navigation, and the page the hash names. */
export function App() {
  const [page, setPage] = useState<Page>(() => pageOf(location.hash));
  /** The last puzzle sent from Scan to Play, numbered so that sending the same one again counts. */
  const [incoming, setIncoming] = useState<Incoming | null>(null);
  useEffect(() => {
    // Follows the hash as links and the back button change it.
    const onHash = () => setPage(pageOf(location.hash));
    addEventListener("hashchange", onHash);
    return () => removeEventListener("hashchange", onHash);
  }, []);

  return (
    <div className="app">
      <header className="bar">
        <a className="brand" href="#/">
          <img src="/icon.svg" alt="" width={28} height={28} />
          <span>Twistforge</span>
        </a>
        <nav>
          <a href="#/" aria-current={page === "play" ? "page" : undefined}>
            Play
          </a>
          <a href="#/scan" aria-current={page === "scan" ? "page" : undefined}>
            Scan
          </a>
          <a href="#/status" aria-current={page === "status" ? "page" : undefined}>
            Status
          </a>
        </nav>
      </header>
      {/* Play and Scan stay mounted, only hidden, so a puzzle being played or painted survives a
          visit to another page. The view ignores a zero-sized stage, so hiding it costs nothing. */}
      <PlayPage active={page === "play"} incoming={incoming} />
      <ScanPage
        active={page === "scan"}
        onSend={(scan) => {
          setIncoming((last) => ({ scan, id: (last?.id ?? 0) + 1 }));
          location.hash = "#/";
        }}
      />
      {page === "status" && <StatusPage />}
    </div>
  );
}
