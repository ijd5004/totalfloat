// What the page shows first: the start screen when `serve` was started with
// no location and nothing has been opened yet, and the app otherwise.

import { type ReactNode, useEffect, useState } from "react";

import type { Api } from "../api";
import { StartScreen } from "./StartScreen";

interface Props {
  api: Api;
  /** The app, shown once a schedule is open. */
  children: ReactNode;
}

export function Start({ api, children }: Props) {
  const [showing, setShowing] = useState<boolean | null>(null);
  useEffect(() => {
    let live = true;
    api
      .start()
      .then((start) => {
        if (live) setShowing(start.showing);
      })
      // A server that can't say shows the app, which reports what's wrong.
      .catch(() => {
        if (live) setShowing(false);
      });
    return () => {
      live = false;
    };
  }, [api]);
  if (showing === null) return null;
  if (showing) return <StartScreen api={api} onOpened={() => setShowing(false)} />;
  return <>{children}</>;
}
