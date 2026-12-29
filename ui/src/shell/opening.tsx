// Opening a schedule from the page, for `serve` started with no file: the
// File section's "Open a schedule…" and "Open the sample", and a section of
// the schedules opened lately. Until something is opened the app shows an
// empty schedule, and every command that needs one is disabled. A box floats
// over the empty app offering to open a file; it blocks nothing, and once
// closed it stays closed for the browser tab's session.

import { type ReactNode, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";

import { type Api, type StartState, failure } from "../api";
import type { Registry } from "../commands";
import type { Say } from "../history/words";

/** What a server that doesn't open files answers, or one that can't say. */
const OPENS_NOTHING: StartState = { schema: "totalfloat.start/1", showing: false, opens_files: false, recent: [] };

/** Where a closed open box is remembered: the browser tab's session, so a reload keeps it closed. */
const BOX_CLOSED = "totalfloat.open-box-closed";

/** Whether the open box was closed earlier in this tab's session. */
function boxClosed(): boolean {
  try {
    return sessionStorage.getItem(BOX_CLOSED) === "closed";
  } catch {
    return false;
  }
}

/**
 * The box offering to open a schedule, floating over the empty app. It is a
 * non-modal dialog: the app behind it works as it does without it. It takes
 * focus only when nothing else has it, and Esc in it closes it alone. When
 * it goes while it has focus, because a schedule opened here or in another
 * page, the grid takes the focus.
 */
function OpenBox({ onOpen, onClose }: { onOpen: () => void; onClose: () => void }) {
  const node = useRef<HTMLDivElement>(null);
  const open = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    const active = document.activeElement;
    if (active === null || active === document.body) open.current?.focus();
  }, []);
  useLayoutEffect(() => {
    const shown = node.current;
    // Runs before the box leaves the page, so the focus it holds can still be seen.
    return () => {
      if (shown?.contains(document.activeElement)) document.querySelector<HTMLElement>(".grid-body")?.focus();
    };
  }, []);
  return (
    <div
      ref={node}
      className="open-box"
      role="dialog"
      aria-modal="false"
      aria-labelledby="open-box-title"
      aria-describedby="open-box-words"
      onKeyDown={(event) => {
        if (event.key !== "Escape") return;
        // The box's Esc: nothing behind it hears it.
        event.preventDefault();
        event.stopPropagation();
        onClose();
      }}
    >
      <div className="open-box-head">
        <h2 id="open-box-title">Open a schedule</h2>
        <button type="button" className="explain-close" aria-label="Close" title="Close (Esc)" onClick={onClose}>
          ×
        </button>
      </div>
      <p id="open-box-words" className="muted">
        A .xer file, or an MS Project .xml file. The Menu opens one too.
      </p>
      <button type="button" ref={open} className="open-box-open" onClick={onOpen}>
        Choose a file…
      </button>
    </div>
  );
}

/** What a schedule opened lately is, as its Menu item says it. */
function kindWords(entry: StartState["recent"][number]): string {
  if (!entry.found) return "not found";
  return entry.kind === "store" ? "history" : "read-only";
}

/**
 * Registers the open commands on `registry` and gates the others on a
 * schedule being open. `load` shows what the server shows; `say` reports.
 * Returns whether nothing is open yet (`empty`), whether the commands that
 * need a schedule wait (`gated`: also until the server says), the hidden
 * file field to render, and the open box to float over the empty app
 * (`box`, null when it isn't showing). `load` is called after each open.
 */
export function useOpening({
  api,
  registry,
  load,
  say,
  location,
}: {
  api: Api;
  registry: Registry;
  load: () => Promise<unknown>;
  say: Say;
  /** The location shown, so the list is asked for again when it changes. */
  location: string | null;
}): { empty: boolean; gated: boolean; field: ReactNode; box: ReactNode } {
  const [start, setStart] = useState<StartState | null>(null);
  const [closed, setClosed] = useState(boxClosed);
  const picker = useRef<HTMLInputElement>(null);
  const busy = useRef(false);
  const empty = start?.showing === true;
  const gated = start === null || empty;

  const ask = useCallback(() => {
    api.start().then(
      (state) => setStart(state),
      // A server that can't say opens nothing; once it has said, what it said stands.
      () => setStart((known) => known ?? OPENS_NOTHING),
    );
  }, [api]);
  // Asked again whenever the schedule shown changes, from this page or another.
  useEffect(() => ask(), [ask, location]);

  useEffect(() => {
    registry.whenOpen(() => !gated);
    return () => registry.whenOpen(() => true);
  }, [registry, gated]);

  /** Opens with `open`, then shows what was opened and lists it. */
  const opening = useCallback(
    async (what: string, open: () => Promise<unknown>) => {
      if (busy.current) return;
      busy.current = true;
      say(`Opening ${what}…`);
      try {
        await open();
        await load();
        ask();
        say(`Opened ${what}.`, "done");
      } catch (error) {
        const { message, hint } = failure(error, `${what} couldn't be opened.`);
        say(message, "bad", hint);
      } finally {
        busy.current = false;
      }
    },
    [load, ask, say],
  );

  // Picks a file to open, unless an open is under way: a second pick then would be dropped unsaid.
  const pick = useCallback(() => {
    if (!busy.current) picker.current?.click();
  }, []);

  const opensFiles = start?.opens_files === true;
  const recent = start?.recent;
  useEffect(() => {
    if (!opensFiles) return;
    const removers = [
      registry.register({
        id: "file.open",
        name: "Open a schedule: a .xer or MS Project .xml file",
        label: "Open a schedule…",
        group: "File",
        keys: [],
        anytime: true,
        rank: -2,
        run: pick,
      }),
      registry.register({
        id: "file.sample",
        name: "Open the sample schedule",
        label: "Open the sample",
        group: "File",
        keys: [],
        anytime: true,
        rank: -1,
        run: () => void opening("the sample", () => api.openSample()),
      }),
      ...(recent ?? []).map((entry, at) =>
        registry.register({
          id: `file.recent-${at}`,
          name: `Open ${entry.name}, opened lately (${kindWords(entry)})`,
          label: `${entry.name} (${kindWords(entry)})`,
          group: "Opened lately",
          keys: [],
          anytime: true,
          enabled: () => entry.found,
          run: () => void opening(entry.name, () => api.openRecent(entry.location)),
        }),
      ),
    ];
    return () => {
      for (const remove of removers) remove();
    };
  }, [registry, api, opensFiles, recent, opening, pick]);

  const field = opensFiles ? (
    <input
      ref={picker}
      type="file"
      accept=".xer,.xml"
      aria-label="Schedule file"
      hidden
      onChange={(event) => {
        const file = event.target.files?.[0];
        // Picking the same file again still opens it.
        event.target.value = "";
        if (file) void opening(file.name, () => api.openFile(file.name, file));
      }}
    />
  ) : null;

  const close = useCallback(() => {
    try {
      sessionStorage.setItem(BOX_CLOSED, "closed");
    } catch {
      // Storage refused: the box stays closed until the page is loaded again.
    }
    // Focus goes to the Menu, where "Open a schedule…" still is.
    document.querySelector<HTMLElement>(".menu-button .title-button")?.focus();
    setClosed(true);
  }, []);
  const box =
    empty && opensFiles && !closed ? <OpenBox onOpen={pick} onClose={close} /> : null;
  return { empty, gated, field, box };
}
