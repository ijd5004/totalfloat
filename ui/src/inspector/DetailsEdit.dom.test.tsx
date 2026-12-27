// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { useSyncExternalStore } from "react";
import { afterEach, describe, expect, it } from "vitest";

import { Api, type Fields, type Links } from "../api";
import { type DateFormat, DEFAULT_DATES, showDates } from "../dates";
import { Editing, changesWaiting } from "../edit/editing";
import { sample } from "../edit/fixture";
import { DEFAULT_ARRANGEMENT, arrange, buildModel } from "../grid/model";
import { View } from "../view";
import { isDetailKey } from "./detailEdits";
import { Inspector, type InspectorEditing } from "./Inspector";

afterEach(cleanup);

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });

const LINKS: Links = { schema: "totalfloat.links/1", count: 0, id: [], predecessor: [], successor: [], type: [], lag_hours: [], driving: [] };

const FIELDS: Fields = {
  schema: "totalfloat.fields/1",
  activity_codes: [
    { name: "Phase", values: [{ value: "DESIGN", description: "Design" }, { value: "BUILD", description: "Build" }] },
    { name: "Area", values: [{ value: "E1", description: "East" }] },
    // Another project's Phase.
    { name: "Phase", values: [{ value: "BUILD", description: "Build" }, { value: "CLOSE", description: "Close" }] },
  ],
  activity_udfs: [
    { label: "Owner", data_type: "text" },
    { label: "Weight", data_type: "number" },
  ],
  notebook_topics: ["Scope", "Basis", "risk", "Access"],
};

/**
 * A server holding A2's details, answering each edit preview and keeping
 * the edits each one sent. With `refuse`, an edit of that op is refused with
 * the server's message.
 */
function server(refuse?: { op: string; message: string; hint: string }, notes = "Scope: First line\nsecond line\n\nRisk: Late steel") {
  const previews: { op: string }[][] = [];
  const api = new Api("token", (input, init) => {
    const url = new URL(String(input), "http://x");
    if (url.pathname.endsWith("/explain")) return Promise.resolve(json({ schema: "totalfloat.explain/1", chains: [] }));
    if (url.pathname.endsWith("/query")) {
      return Promise.resolve(
        json({
          schema: "totalfloat.query/1",
          file: "x",
          total: 1,
          offset: 0,
          limit: 0,
          returned: 1,
          columns: [],
          rows: [
            {
              id: 2,
              notes,
              "code:Phase": "DESIGN",
              "code:Area": null,
              "udf:Owner": "Pat",
              "udf:Weight": null,
              "udf:Pour": "2026-01-05 08:00",
            },
          ],
        }),
      );
    }
    if (url.pathname.endsWith("/assignments")) {
      return Promise.resolve(
        json({
          schema: "totalfloat.assignments/1",
          activity: 2,
          assignments: [
            { id: 11, resource: "CRANE", role: "LEAD", budgeted_units: 8, remaining_units: 7.255 },
            { id: 12, resource: "CREW", role: null, budgeted_units: 24, remaining_units: 16 },
            { id: 13, resource: null, role: "PM", budgeted_units: 4, remaining_units: 4 },
          ],
        }),
      );
    }
    if (url.pathname.endsWith("/edit")) {
      const body = JSON.parse(String(init?.body ?? "{}")) as { edits: { op: string }[] };
      previews.push(body.edits);
      const refused = refuse ? body.edits.findIndex((edit) => edit.op === refuse.op) : -1;
      if (refuse && refused >= 0) {
        return Promise.resolve(
          json(
            {
              schema: "totalfloat.error/1",
              error: {
                code: "edits-refused",
                message: "1 of 1 edits was refused, so nothing was changed",
                hint: "correct it and run again",
                problems: [{ code: "bad-value", edit: refused + 1, message: refuse.message, hint: refuse.hint, source: `edit ${refused + 1}` }],
              },
            },
            422,
          ),
        );
      }
      return Promise.resolve(
        json({
          schema: "totalfloat.edit/1",
          file: "plant.tfdb@main",
          output: null,
          applied: body.edits.map((edit) => edit.op),
          warnings: [],
          projects: [{ id: 7, code: "P", scheduled_finish: "2026-01-12 17:00", previous_finish: "2026-01-12 17:00", changed_dates_or_float: 0, became_critical_total: 0, left_critical_total: 0 }],
        }),
      );
    }
    throw new Error(`nothing to answer ${url.pathname}`);
  });
  return { api, previews };
}

/** The inspector on A2, editing through the page's flow, as the shell wires it. */
function inspect(api: Api, { fields = FIELDS, dates }: { fields?: Fields; dates?: DateFormat } = {}) {
  const rows = sample();
  const view = new View();
  view.publish({ rows, arranged: arrange(buildModel(rows), DEFAULT_ARRANGEMENT), top: 0, height: 400, rowHeight: 22, active: 2, bodyTop: 0 });
  const editing = new Editing(api, null);
  editing.show({ rows, head: "h1", writable: true });
  function Wired() {
    const state = useSyncExternalStore(editing.subscribe, editing.state);
    const edit: InspectorEditing = {
      enabled: true,
      values: state.values,
      marks: state.marks,
      commit: (typed) => void editing.commit(typed),
      details: {
        enabled: true,
        waiting: changesWaiting(state).filter((change) => isDetailKey(change.key)),
        marks: state.marks,
        change: (change) => void editing.change([change]),
        drop: (key) => void editing.drop(key),
      },
    };
    return <Inspector api={api} view={view} links={LINKS} fields={fields} edit={edit} dates={dates} onClose={() => {}} />;
  }
  render(<Wired />);
  return editing;
}

async function settle(ms = 200) {
  await act(async () => {
    await new Promise((done) => setTimeout(done, ms));
  });
}

/** Opens a collapsed section by its title. */
function section(title: string): HTMLElement {
  const summary = screen.getByText(title, { selector: "summary" });
  const details = summary.closest("details") as HTMLDetailsElement;
  details.open = true;
  return details;
}

/** Types into a field and presses Enter. */
function enter(field: HTMLElement, text: string) {
  fireEvent.focus(field);
  fireEvent.change(field, { target: { value: text } });
  fireEvent.keyDown(field, { key: "Enter" });
}

describe("the inspector's detail edits", () => {
  it("assigns a resource with units, sets an assignment's units and unassigns, each one edit in the preview", async () => {
    const { api, previews } = server();
    inspect(api);
    await settle();
    const resources = within(section("Resources"));
    // Assign, with units.
    fireEvent.change(resources.getByLabelText("Resource ID or name"), { target: { value: "WELDER" } });
    fireEvent.change(resources.getByLabelText("Units"), { target: { value: "40" } });
    fireEvent.click(resources.getByRole("button", { name: "Assign" }));
    await settle(50);
    expect(previews.at(-1)).toEqual([{ op: "assign_resource", activity: "A2", resource: "WELDER", units: 40 }]);
    expect(resources.getByText("WELDER").closest("li")?.textContent).toBe("WELDER, 40 unitsAdding");
    // The units of one already on it.
    enter(resources.getByLabelText("Remaining units of CREW"), "24");
    await settle(50);
    expect(previews.at(-1)).toHaveLength(2);
    expect(previews.at(-1)?.[1]).toEqual({ op: "set_assignment_units", activity: "A2", resource: "CREW", remaining_units: 24 });
    // Unassign.
    fireEvent.click(resources.getByRole("button", { name: "Unassign CRANE" }));
    await settle(50);
    expect(previews.at(-1)).toHaveLength(3);
    expect(previews.at(-1)?.[2]).toEqual({ op: "unassign_resource", activity: "A2", resource: "CRANE" });
    expect(resources.getByRole("button", { name: "Keep CRANE" })).toBeTruthy();
  });

  it("shows each assignment's units, and offers no unassign of a role a resource fills", async () => {
    const { api, previews } = server();
    inspect(api);
    await settle();
    const resources = within(section("Resources"));
    const crew = resources.getByLabelText("Remaining units of CREW") as HTMLInputElement;
    expect(crew.value).toBe("16");
    expect(crew.closest("li")?.textContent).toBe("CREWleft of 24");
    // CRANE fills LEAD: LEAD has no row, so nothing offers to take it off.
    const crane = resources.getByLabelText("Remaining units of CRANE") as HTMLInputElement;
    expect(crane.closest("li")?.textContent).toBe("CRANE as LEADleft of 8");
    // Rounded to read, and typed in as held.
    expect(crane.value).toBe("7.26");
    fireEvent.focus(crane);
    expect(crane.value).toBe("7.255");
    fireEvent.blur(crane);
    expect(resources.queryByRole("button", { name: "Unassign LEAD" })).toBeNull();
    // PM has no resource: it's listed with its units, and can be unassigned.
    expect(resources.getByText("PM").closest("li")?.textContent).toBe("PM (role), 4 left of 4");
    expect(resources.getByRole("button", { name: "Unassign PM" })).toBeTruthy();
    // Back to what's held: the change is dropped, with nothing sent for it.
    enter(crew, "24");
    await settle(50);
    expect(previews).toEqual([[{ op: "set_assignment_units", activity: "A2", resource: "CREW", remaining_units: 24 }]]);
    enter(crew, "16.0");
    await settle(50);
    expect(previews).toHaveLength(1);
    expect(crew.value).toBe("16");
    expect(crew.closest("li")?.className).not.toContain("typed");
  });

  it("assigns and unassigns a role", async () => {
    const { api, previews } = server();
    inspect(api);
    await settle();
    const resources = within(section("Resources"));
    fireEvent.click(resources.getByRole("button", { name: "Unassign PM" }));
    await settle(50);
    expect(previews.at(-1)).toEqual([{ op: "unassign_role", activity: "A2", role: "PM" }]);
    fireEvent.change(resources.getByLabelText("Assign a"), { target: { value: "role" } });
    fireEvent.change(resources.getByLabelText("Role ID or name"), { target: { value: "ENG" } });
    fireEvent.click(resources.getByRole("button", { name: "Assign" }));
    await settle(50);
    expect(previews.at(-1)?.[1]).toEqual({ op: "assign_role", activity: "A2", role: "ENG" });
  });

  it("assigns a role a resource fills as a role with no resource, and refuses one with no resource already", async () => {
    const { api, previews } = server();
    inspect(api);
    await settle();
    const resources = within(section("Resources"));
    fireEvent.change(resources.getByLabelText("Assign a"), { target: { value: "role" } });
    fireEvent.change(resources.getByLabelText("Role ID or name"), { target: { value: "LEAD" } });
    fireEvent.click(resources.getByRole("button", { name: "Assign" }));
    await settle(50);
    expect(previews.at(-1)).toEqual([{ op: "assign_role", activity: "A2", role: "LEAD" }]);
    expect(resources.getByRole("button", { name: "Don't add LEAD" })).toBeTruthy();
    fireEvent.change(resources.getByLabelText("Role ID or name"), { target: { value: "pm" } });
    fireEvent.click(resources.getByRole("button", { name: "Assign" }));
    expect(resources.getByRole("alert").textContent).toBe("pm is on A2 already");
  });

  it("keeps a resource's waiting units when its unassign is taken back", async () => {
    const { api, previews } = server();
    inspect(api);
    await settle();
    const resources = within(section("Resources"));
    enter(resources.getByLabelText("Remaining units of CREW"), "24");
    await settle(50);
    fireEvent.click(resources.getByRole("button", { name: "Unassign CREW" }));
    await settle(50);
    fireEvent.click(resources.getByRole("button", { name: "Keep CREW" }));
    await settle(50);
    expect(previews.at(-1)).toEqual([{ op: "set_assignment_units", activity: "A2", resource: "CREW", remaining_units: 24 }]);
    expect((resources.getByLabelText("Remaining units of CREW") as HTMLInputElement).value).toBe("24");
  });

  it("refuses units that aren't a number, and a resource already on the activity, without sending them", async () => {
    const { api, previews } = server();
    inspect(api);
    await settle();
    const resources = within(section("Resources"));
    fireEvent.change(resources.getByLabelText("Resource ID or name"), { target: { value: "WELDER" } });
    fireEvent.change(resources.getByLabelText("Units"), { target: { value: "lots" } });
    fireEvent.click(resources.getByRole("button", { name: "Assign" }));
    expect(resources.getByRole("alert").textContent).toContain(`"lots" isn't a number of units`);
    // Names match as the server matches them, ignoring case.
    fireEvent.change(resources.getByLabelText("Resource ID or name"), { target: { value: "crew" } });
    fireEvent.change(resources.getByLabelText("Units"), { target: { value: "" } });
    fireEvent.click(resources.getByRole("button", { name: "Assign" }));
    expect(resources.getByRole("alert").textContent).toBe("crew is on A2 already");
    await settle(50);
    expect(previews).toEqual([]);
  });

  it("sets and clears a code from its type's values, and sets and clears a user field", async () => {
    const { api, previews } = server();
    inspect(api);
    await settle();
    const codes = within(section("Codes and fields"));
    const area = codes.getByLabelText("Area of A2");
    // The type's values to pick from, searched as typed.
    const options = [...(document.getElementById(area.getAttribute("list") ?? "")?.querySelectorAll("option") ?? [])].map((o) => o.value);
    expect(options).toEqual(["E1"]);
    // Projects' types of one name are one box, with all their values.
    const phase = codes.getByLabelText("Phase of A2");
    expect([...(document.getElementById(phase.getAttribute("list") ?? "")?.querySelectorAll("option") ?? [])].map((o) => o.value)).toEqual(["DESIGN", "BUILD", "CLOSE"]);
    enter(area, "E1");
    await settle(50);
    expect(previews.at(-1)).toEqual([{ op: "set_code", activity: "A2", code_type: "Area", value: "E1" }]);
    enter(codes.getByLabelText("Phase of A2"), "");
    await settle(50);
    expect(previews.at(-1)?.[1]).toEqual({ op: "clear_code", activity: "A2", code_type: "Phase" });
    enter(codes.getByLabelText("Weight of A2"), "12.5");
    await settle(50);
    expect(previews.at(-1)?.[2]).toEqual({ op: "set_udf", activity: "A2", field: "Weight", value: "12.5" });
    enter(codes.getByLabelText("Owner of A2"), "");
    await settle(50);
    expect(previews.at(-1)?.[3]).toEqual({ op: "clear_udf", activity: "A2", field: "Owner" });
  });

  it("sends nothing for a value put back as it was", async () => {
    const { api, previews } = server();
    inspect(api);
    await settle();
    const codes = within(section("Codes and fields"));
    enter(codes.getByLabelText("Phase of A2"), "DESIGN");
    await settle(50);
    expect(previews).toEqual([]);
  });

  it("shows the server's refusal of a value of the wrong type under its field", async () => {
    const { api } = server({ op: "set_udf", message: `Weight takes a number, not "heavy"`, hint: "type a number such as 12.5" });
    inspect(api);
    await settle();
    const codes = within(section("Codes and fields"));
    enter(codes.getByLabelText("Weight of A2"), "heavy");
    await settle(50);
    const field = codes.getByLabelText("Weight of A2").closest("dd") as HTMLElement;
    expect(within(field).getByRole("alert").textContent).toBe(`Weight takes a number, not "heavy" (type a number such as 12.5)`);
  });

  it("edits, deletes and adds a note under its topic, and sends nothing for one saved unedited", async () => {
    const { api, previews } = server();
    inspect(api);
    await settle();
    const notes = within(section("Notes"));
    // Unedited: left as stored.
    fireEvent.click(notes.getByRole("button", { name: "Edit the note under Scope" }));
    expect((notes.getByLabelText("Note under Scope") as HTMLTextAreaElement).value).toBe("First line\nsecond line");
    fireEvent.click(notes.getByRole("button", { name: "Save" }));
    await settle(50);
    expect(previews).toEqual([]);
    // Edited.
    fireEvent.click(notes.getByRole("button", { name: "Edit the note under Scope" }));
    fireEvent.change(notes.getByLabelText("Note under Scope"), { target: { value: "First line\nrevised" } });
    fireEvent.click(notes.getByRole("button", { name: "Save" }));
    await settle(50);
    expect(previews.at(-1)).toEqual([{ op: "set_note", activity: "A2", topic: "Scope", text: "First line\nrevised" }]);
    fireEvent.click(notes.getByRole("button", { name: "Delete the note under Risk" }));
    await settle(50);
    expect(previews.at(-1)?.[1]).toEqual({ op: "delete_note", activity: "A2", topic: "Risk" });
    fireEvent.change(notes.getByLabelText("Notebook topic"), { target: { value: "Basis" } });
    fireEvent.change(notes.getByLabelText("New note"), { target: { value: "Quantities from the take-off" } });
    fireEvent.click(notes.getByRole("button", { name: "Add note" }));
    await settle(50);
    expect(previews.at(-1)?.[2]).toEqual({ op: "add_note", activity: "A2", topic: "Basis", text: "Quantities from the take-off" });
    expect(notes.getByText("Quantities from the take-off")).toBeTruthy();
  });

  it("offers the file's notebook topics, less those the activity has a note under", async () => {
    const { api } = server();
    inspect(api);
    await settle();
    const notes = within(section("Notes"));
    const offered = () => {
      const list = (notes.getByLabelText("Notebook topic") as HTMLInputElement).list;
      return [...(list?.options ?? [])].map((option) => option.value);
    };
    // A2 has notes under Scope and Risk, in any case.
    expect(offered()).toEqual(["Basis", "Access"]);
    fireEvent.change(notes.getByLabelText("Notebook topic"), { target: { value: "Basis" } });
    fireEvent.change(notes.getByLabelText("New note"), { target: { value: "Quantities from the take-off" } });
    fireEvent.click(notes.getByRole("button", { name: "Add note" }));
    await settle(50);
    // One being added is held too.
    expect(offered()).toEqual(["Access"]);
  });

  it("refuses a second note under a topic that has one, without sending it", async () => {
    const { api, previews } = server();
    inspect(api);
    await settle();
    const notes = within(section("Notes"));
    fireEvent.change(notes.getByLabelText("Notebook topic"), { target: { value: "risk" } });
    fireEvent.change(notes.getByLabelText("New note"), { target: { value: "Again" } });
    fireEvent.click(notes.getByRole("button", { name: "Add note" }));
    expect(notes.getByRole("alert").textContent).toBe("A2 has a note under risk already; edit that one");
    await settle(50);
    expect(previews).toEqual([]);
  });

  it("says an edited note is saved as plain text, and offers no edit of a note with no topic", async () => {
    const { api } = server(undefined, "Scope: First line\n\nLoose words");
    inspect(api);
    await settle();
    const notes = within(section("Notes"));
    expect(notes.getByText("Loose words")).toBeTruthy();
    expect(notes.getAllByRole("button", { name: /^Edit the note/ }).map((b) => b.getAttribute("aria-label"))).toEqual(["Edit the note under Scope"]);
    expect(notes.getAllByRole("button", { name: /^Delete the note/ })).toHaveLength(1);
    fireEvent.click(notes.getByRole("button", { name: "Edit the note under Scope" }));
    expect(notes.getByText(/^Saved as plain text/).textContent).toBe("Saved as plain text, a paragraph a line: lists, links and other formatting in the note are lost.");
  });

  it("edits one note at a time, so unsaved text isn't lost", async () => {
    const { api } = server();
    inspect(api);
    await settle();
    const notes = within(section("Notes"));
    fireEvent.click(notes.getByRole("button", { name: "Edit the note under Scope" }));
    expect((notes.getByRole("button", { name: "Edit the note under Risk" }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(notes.getByRole("button", { name: "Cancel" }));
    expect((notes.getByRole("button", { name: "Edit the note under Risk" }) as HTMLButtonElement).disabled).toBe(false);
  });

  it("shows a date field in the date format chosen, and takes it as the server does", async () => {
    const { api, previews } = server();
    const fields: Fields = { ...FIELDS, activity_udfs: [{ label: "Pour", data_type: "start-date" }] };
    const format = { style: "dd/mm/yyyy", time: false } as const;
    showDates(format);
    try {
      inspect(api, { fields, dates: format });
      await settle();
      const pour = within(section("Codes and fields")).getByLabelText("Pour of A2") as HTMLInputElement;
      expect(pour.value).toBe("05/01/2026");
      fireEvent.focus(pour);
      expect(pour.value).toBe("2026-01-05 08:00");
      // The same date, as typed: nothing to change.
      fireEvent.keyDown(pour, { key: "Enter" });
      // Still in the box after Enter: it keeps the value as typed.
      expect(pour.value).toBe("2026-01-05 08:00");
      fireEvent.change(pour, { target: { value: "2026-01-06 08:00" } });
      fireEvent.keyDown(pour, { key: "Enter" });
      await settle(50);
      // Only the changed date was sent.
      expect(previews).toEqual([[{ op: "set_udf", activity: "A2", field: "Pour", value: "2026-01-06 08:00" }]]);
      expect(pour.value).toBe("2026-01-06 08:00");
      fireEvent.blur(pour);
      expect(pour.value).toBe("06/01/2026");
    } finally {
      showDates(DEFAULT_DATES);
    }
  });

  it("shows a refusal of a role waiting to be added under its own row only", async () => {
    const { api } = server({ op: "assign_role", message: "A2 is finished, so it takes no new roles", hint: "assign the role to work still to do" });
    inspect(api);
    await settle();
    const resources = within(section("Resources"));
    fireEvent.change(resources.getByLabelText("Assign a"), { target: { value: "role" } });
    fireEvent.change(resources.getByLabelText("Role ID or name"), { target: { value: "LEAD" } });
    fireEvent.click(resources.getByRole("button", { name: "Assign" }));
    await settle(50);
    const alerts = resources.getAllByRole("alert");
    expect(alerts).toHaveLength(1);
    expect(alerts[0]?.closest("li")?.className).toContain("adding");
  });

  it("keeps a units refusal under its resource while the resource is being unassigned", async () => {
    const { api } = server({ op: "set_assignment_units", message: "CREW's units can't be set on a finished assignment", hint: "unassign it instead" });
    inspect(api);
    await settle();
    const resources = within(section("Resources"));
    enter(resources.getByLabelText("Remaining units of CREW"), "24");
    await settle(50);
    expect(resources.getByRole("alert").textContent).toContain("CREW's units can't be set");
    fireEvent.click(resources.getByRole("button", { name: "Unassign CREW" }));
    await settle(50);
    const alert = resources.getByRole("alert");
    expect(alert.textContent).toContain("CREW's units can't be set");
    expect(alert.closest("li")?.className).toContain("removed");
  });

  it("keeps the details read-only where the schedule can't be edited", async () => {
    const { api } = server();
    const rows = sample();
    const view = new View();
    view.publish({ rows, arranged: arrange(buildModel(rows), DEFAULT_ARRANGEMENT), top: 0, height: 400, rowHeight: 22, active: 2, bodyTop: 0 });
    render(<Inspector api={api} view={view} links={LINKS} fields={FIELDS} edit={{ enabled: false, values: new Map(), marks: new Map(), commit: () => {} }} onClose={() => {}} />);
    await settle();
    expect(within(section("Resources")).queryByRole("button", { name: "Assign" })).toBeNull();
    expect(within(section("Notes")).queryByRole("button", { name: "Add note" })).toBeNull();
    expect(within(section("Codes and fields")).queryByRole("textbox")).toBeNull();
  });
});
