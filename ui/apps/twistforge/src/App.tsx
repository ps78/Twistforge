// The app shell: a slim header and two pages, chosen by the URL hash so a link (and the PWA's
// offline shell) always lands on the right one without a router.

import { useEffect, useState } from "react";
import { PlayPage } from "./play/PlayPage";
import { StatusPage } from "./StatusPage";

/** The app's two pages. */
type Page = "play" | "status";

/** The page a URL hash names; anything but `#/status` is the Play page. */
const pageOf = (hash: string): Page => (hash === "#/status" ? "status" : "play");

/** The whole app: the header with its navigation, and the page the hash names. */
export function App() {
  const [page, setPage] = useState<Page>(() => pageOf(location.hash));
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
          <a href="#/status" aria-current={page === "status" ? "page" : undefined}>
            Status
          </a>
        </nav>
      </header>
      {/* The Play page stays mounted, only hidden, so its puzzle, moves and solution survive a visit
          to the Status page. The view ignores a zero-sized stage, so hiding it costs nothing. */}
      <PlayPage active={page === "play"} />
      {page === "status" && <StatusPage />}
    </div>
  );
}
