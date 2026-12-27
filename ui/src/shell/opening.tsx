// Opening a schedule from the page, for `serve` started with no file: the
// File section's "Open a schedule…" and "Open the sample", and a section of
// the schedules opened lately. Until something is opened the app shows an
// empty schedule, and every command that needs one is disabled.

import { type ReactNode, useCallback, useEffect, useRef, useState } from "react";

import { type Api, type StartState, failure } from "../api";
import type { Registry } from "../commands";
import type { Say } from "../history/words";

/** What a server that doesn't open files answers, or one that can't say. */
const OPENS_NOTHING: StartState = { schema: "totalfloat.start/1", showing: false, opens_files: false, recent: [] };

/** What a schedule opened lately is, as its Menu item says it. */
function kindWords(entry: StartState["recent"][number]): string {
  if (!entry.found) return "not found";
  return entry.kind === "store" ? "history" : "read-only";
}

/**
 * Registers the open commands on `registry` and gates the others on a
 * schedule being open. `load` shows what the server shows; `say` reports.
 * Returns whether nothing is open yet (`empty`), whether the commands that
 * need a schedule wait (`gated`: also until the server says), how many
 * schedules this page has opened, and the hidden file field to render.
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
}): { empty: boolean; gated: boolean; opened: number; field: ReactNode } {
  const [start, setStart] = useState<StartState | null>(null);
  const [opened, setOpened] = useState(0);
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
        setOpened((n) => n + 1);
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
        run: () => picker.current?.click(),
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
  }, [registry, api, opensFiles, recent, opening]);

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
  return { empty, gated, opened, field };
}
