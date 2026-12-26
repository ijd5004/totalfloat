// What the page shows first: the start screen when `serve` was started with
// no location and nothing has been opened yet, and the app otherwise.

import { type ReactNode, useEffect, useState } from "react";

import type { Api } from "../api";
import type { StartState } from "../api/types";
import { StartScreen } from "./StartScreen";

interface Props {
  api: Api;
  /** The app, shown once a schedule is open. */
  children: ReactNode;
}

export function Start({ api, children }: Props) {
  const [state, setState] = useState<StartState | null>(null);
  const [opened, setOpened] = useState(false);
  useEffect(() => {
    let live = true;
    api
      .start()
      .then((start) => {
        if (live) setState(start);
      })
      // A server that can't say shows the app, which reports what's wrong.
      .catch(() => {
        if (live) setOpened(true);
      });
    return () => {
      live = false;
    };
  }, [api]);
  if (opened || state?.showing === false) return <>{children}</>;
  if (state === null) return null;
  return <StartScreen api={api} recent={state.recent} onOpened={() => setOpened(true)} />;
}
