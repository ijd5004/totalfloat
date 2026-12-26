// The start screen, for `totalfloat serve` with no location: open an XER
// or MS Project XML file picked here, the built-in sample, or a schedule
// `serve` opened lately. A picked file or the sample is shown read-only; the
// file is sent to the local server and nothing is written to disk. A history
// store from the list opens as `serve` opens it, taking changes.

import { useRef, useState } from "react";

import { type Api, failure } from "../api";
import type { StartState } from "../api/types";

interface Props {
  api: Api;
  /** The schedules `serve` opened lately, latest first. */
  recent: StartState["recent"];
  /** Called once a schedule is open, to show it. */
  onOpened: () => void;
}

export function StartScreen({ api, recent, onOpened }: Props) {
  const picker = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [failed, setFailed] = useState<{ message: string; hint: string } | null>(null);

  const open = async (what: string, opening: () => Promise<unknown>) => {
    setBusy(what);
    setFailed(null);
    try {
      await opening();
      onOpened();
    } catch (error) {
      setFailed(failure(error, `${what} couldn't be opened.`));
      setBusy(null);
    }
  };

  const picked = (files: FileList | null) => {
    const file = files?.[0];
    if (!file) return;
    void open(file.name, () => api.openFile(file.name, file));
  };

  return (
    <main className="start-screen">
      <h1>TotalFloat</h1>
      <p>Open a schedule to see its activities, dates, float and critical path.</p>
      <div className="start-actions">
        <button type="button" className="primary" disabled={busy !== null} onClick={() => picker.current?.click()}>
          Open a schedule…
        </button>
        <button type="button" disabled={busy !== null} onClick={() => void open("The sample", () => api.openSample())}>
          Open the sample
        </button>
      </div>
      <input
        ref={picker}
        type="file"
        accept=".xer,.xml"
        aria-label="Schedule file"
        hidden
        onChange={(event) => {
          picked(event.currentTarget.files);
          event.currentTarget.value = "";
        }}
      />
      {recent.length > 0 && (
        <section className="start-recent" aria-labelledby="start-recent-heading">
          <h2 id="start-recent-heading">Opened lately</h2>
          <ul>
            {recent.map((item) => (
              <li key={item.location}>
                <button
                  type="button"
                  disabled={busy !== null || !item.found}
                  title={item.location}
                  onClick={() => void open(item.name, () => api.openRecent(item.location))}
                >
                  <span className="start-recent-name">{item.name}</span>
                  <span className="start-recent-where">
                    {item.found ? (item.kind === "store" ? "history, takes changes" : "read-only") : "not found"}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
      <p className="start-note">
        A Primavera P6 .xer export or a file saved from MS Project as XML. It's shown read-only. To make changes, start
        a history for it with <code>totalfloat history init</code> and serve that.
      </p>
      {busy !== null && <p role="status">Opening {busy}…</p>}
      {failed && (
        <div role="alert" className="start-failed">
          <p>{failed.message}</p>
          {failed.hint && <p>{failed.hint}</p>}
        </div>
      )}
    </main>
  );
}
